const unlimited = Number.MAX_SAFE_INTEGER
const budgets = { maxInputBytes: unlimited, maxOutputBytes: unlimited, maxDurationMs: unlimited }
const encodeDefaults = {
    ...budgets, sampleRate: 24000, bitRate: 24000, maxInternalSampleRate: 24000,
    complexity: 2, packetLossPercentage: 0, useDtx: false, useInBandFec: false, tencentHeader: true,
}
const decodeDefaults = { ...budgets, sampleRate: 24000, lossConcealment: true }
const durationDefaults = { maxInputBytes: unlimited }
const typedArray = Object.getPrototypeOf(Uint8Array.prototype)
const getter = (prototype, key) => Object.getOwnPropertyDescriptor(prototype, key).get
const getKind = getter(typedArray, Symbol.toStringTag)
const getBuffer = getter(typedArray, 'buffer')
const getLength = getter(typedArray, 'byteLength')
const getBufferLength = getter(ArrayBuffer.prototype, 'byteLength')
const values = typedArray.values

function fail(code, message = code) {
    throw Object.assign(new Error(message), { code })
}

function inputLength(input) {
    if (getKind.call(input) !== 'Uint8Array') fail('INVALID_INPUT', 'Expected a Uint8Array')
    try {
        // The ArrayBuffer getter rejects shared storage, including across realms.
        getBufferLength.call(getBuffer.call(input))
        const length = getLength.call(input)
        // Detached and out-of-bounds views masquerade as valid empty views.
        if (length === 0) values.call(input)
        return length
    } catch {
        fail('INVALID_INPUT', 'Expected a valid, non-shared Uint8Array')
    }
}

function validate(options, defaults) {
    if (options === undefined) return defaults
    if (options === null || typeof options !== 'object' || Array.isArray(options)) {
        fail('INVALID_OPTION', 'Expected an options object')
    }
    const result = { ...defaults }
    for (const key of Reflect.ownKeys(options)) {
        if (!Object.hasOwn(defaults, key)) fail('INVALID_OPTION', 'Unknown option ' + String(key))
        const value = options[key]
        if (value === undefined) continue
        const max = Object.hasOwn(budgets, key) ? unlimited : 0xffffffff
        if (typeof defaults[key] === 'boolean'
            ? typeof value !== 'boolean'
            : !Number.isSafeInteger(value) || value < 0 || value > max) {
            fail('INVALID_OPTION', 'Invalid ' + key)
        }
        result[key] = value
    }
    return result
}

/** Instantiate trusted silkr_wasm.wasm bytes without Node, WASI or native imports. */
export async function createSilkr(bytes) {
    const { instance } = await WebAssembly.instantiate(bytes)
    const wasm = instance.exports
    const decoder = new TextDecoder()

    function run(input, options, operation) {
        const length = inputLength(input)
        if (length > options.maxInputBytes) fail('LIMIT_EXCEEDED', 'Exceeded maxInputBytes')
        if (length > 0x7fffffff) fail('ALLOCATION_FAILED', 'Input exceeds wasm32 capacity')
        const output = BigInt(options.maxOutputBytes ?? unlimited)
        const duration = BigInt(options.maxDurationMs ?? unlimited)
        const offset = wasm.silkr_prepare(length, output, duration) >>> 0
        if (!offset) fail('ALLOCATION_FAILED')
        try {
            new Uint8Array(wasm.memory.buffer, offset, length).set(input)
            const size = operation()
            // Allocation can grow memory and detach all previous views.
            const result = new Uint8Array(wasm.memory.buffer, wasm.silkr_result() >>> 0, Math.abs(size))
            if (size < 0) fail(decoder.decode(result))
            return result.slice()
        } finally {
            wasm.silkr_release()
        }
    }

    return {
        encode(input, options) {
            const o = validate(options, encodeDefaults)
            const flags = Number(o.useDtx) | (Number(o.useInBandFec) << 1) | (Number(o.tencentHeader) << 2)
            return run(input, o, () => wasm.silkr_encode(
                o.sampleRate, o.bitRate, o.maxInternalSampleRate, o.complexity, o.packetLossPercentage, flags,
            ))
        },
        decode(input, options) {
            const o = validate(options, decodeDefaults)
            return run(input, o, () => wasm.silkr_decode(o.sampleRate, Number(o.lossConcealment)))
        },
        getDuration(input, options) {
            const o = validate(options, durationDefaults)
            const result = run(input, o, wasm.silkr_duration)
            return Number(new DataView(result.buffer).getBigUint64(0, true))
        },
    }
}
