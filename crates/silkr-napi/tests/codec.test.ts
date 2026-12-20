import assert from 'node:assert/strict'
import { Buffer } from 'node:buffer'
import { setImmediate } from 'node:timers/promises'
import { test } from 'node:test'

import { decode, decodeSync, encode, encodeSync, getDuration, type DecodeOptions, type EncodeOptions } from 'silkr'

const tencentHeader = Buffer.from('\x02#!SILK_V3')
const rate24k = 24000

function tone(rate: number, frames: number): Buffer {
    const bytes = Buffer.alloc((rate / 50) * frames * 2)
    for (let sample = 0; sample < bytes.length / 2; sample++) {
        bytes.writeInt16LE(Math.round(12000 * Math.sin(2 * Math.PI * 437 * sample / rate)), sample * 2)
    }
    return bytes
}

function noise(rate: number, frames: number): Buffer {
    const bytes = Buffer.alloc((rate / 50) * frames * 2)
    let state = 1234567
    for (let offset = 0; offset < bytes.length; offset += 2) {
        state = (Math.imul(1664525, state) + 1013904223) >>> 0
        bytes.writeUInt16LE(state >>> 16, offset)
    }
    return bytes
}

function packetLengths(silk: Buffer): number[] {
    assert.ok(silk.subarray(0, tencentHeader.length).equals(tencentHeader))
    const lengths: number[] = []
    let offset = tencentHeader.length
    while (offset < silk.length) {
        const length = silk.readUInt16LE(offset)
        lengths.push(length)
        offset += 2 + length
    }
    assert.equal(offset, silk.length)
    return lengths
}

test('round-trips Tencent SILK asynchronously and synchronously at 8, 16 and 24 kHz', async () => {
    for (const sampleRate of [8000, 16000, 24000] as const) {
        const pcm = tone(sampleRate, 40)
        const options: EncodeOptions = { sampleRate }
        const decodeOptions: DecodeOptions = { sampleRate }
        const input = new Uint8Array(pcm.length + 13).subarray(5, 5 + pcm.length)
        input.set(pcm)

        const silk: Buffer = await encode(input, options)
        assert.deepEqual(silk, encodeSync(pcm, options))
        assert.equal(packetLengths(silk).length, 40)
        assert.equal(getDuration(silk), 800)

        const output: Buffer = await decode(silk, decodeOptions)
        assert.deepEqual(output, decodeSync(silk, decodeOptions))
        assert.equal(output.byteLength, pcm.byteLength)
        assert.notDeepEqual(output, Buffer.alloc(output.length))
    }
})

test('higher target bit rate increases encoded size on active audio', async () => {
    const pcm = noise(rate24k, 100)
    const [low, high] = await Promise.all([
        encode(pcm, { bitRate: 24000, useDtx: false }),
        encode(pcm, { bitRate: 64000, useDtx: false }),
    ])
    assert.ok(high.length > low.length * 1.25)
    assert.equal(getDuration(low), 2000)
    assert.equal(getDuration(high), 2000)
})

test('DTX emits empty packets and preserves duration when concealing loss', async () => {
    const silence = Buffer.alloc((rate24k / 50) * 150 * 2)
    const withDtx = encodeSync(silence, { useDtx: true })
    const withoutDtx = encodeSync(silence, { useDtx: false })
    assert.equal(packetLengths(withoutDtx).filter(length => length === 0).length, 0)
    assert.ok(packetLengths(withDtx).filter(length => length === 0).length > 75)
    assert.ok(withDtx.length < withoutDtx.length * 0.75)
    assert.equal(getDuration(withDtx), 3000)
    assert.equal((await decode(withDtx)).length, silence.length)
    await assert.rejects(decode(withDtx, { lossConcealment: false }), { code: 'MISSING_PACKET' })
})

test('malformed PCM and SILK produce structured errors in sync and async calls', async () => {
    const badPcm: readonly (readonly [Buffer, string])[] = [
        [Buffer.alloc(0), 'EMPTY_PCM'],
        [Buffer.alloc(3), 'INCOMPLETE_SAMPLE'],
        [Buffer.alloc(958), 'PCM_TOO_SHORT'],
    ]
    for (const [input, code] of badPcm) {
        assert.throws(() => encodeSync(input), { code })
        await assert.rejects(encode(input), { code })
    }

    const silk = encodeSync(tone(rate24k, 2))
    const offset = tencentHeader.length
    const corrupt = Buffer.from(silk)
    corrupt.fill(0, offset + 2, offset + 2 + silk.readUInt16LE(offset))
    const badSilk: readonly (readonly [Buffer, string])[] = [
        [Buffer.alloc(0), 'INVALID_HEADER'],
        [Buffer.from('not a SILK stream'), 'INVALID_HEADER'],
        [tencentHeader, 'EMPTY_STREAM'],
        [silk.subarray(0, offset + 1), 'TRUNCATED_LENGTH'],
        [silk.subarray(0, silk.length - 1), 'TRUNCATED_PACKET'],
        [corrupt, 'CORRUPT_PACKET'],
    ]
    for (const [input, code] of badSilk) {
        assert.throws(() => getDuration(input), { code })
        assert.throws(() => decodeSync(input), { code })
        await assert.rejects(decode(input), { code })
    }
})

test('validates numeric options and rejects shared or unsupported byte views', async () => {
    const pcm = tone(rate24k, 1)
    for (const options of [
        { bitRate: Number.NaN },
        { bitRate: 24000.5 },
        { bitRate: -10 },
        { bitRate: 2 ** 32 + 24000 },
        { packetLossPercentage: 101 },
    ]) {
        assert.throws(() => encodeSync(pcm, options), { code: 'INVALID_OPTION' })
        await assert.rejects(encode(pcm, options), { code: 'INVALID_OPTION' })
    }
    const shared = new Uint8Array(new SharedArrayBuffer(pcm.length))
    assert.throws(() => encodeSync(shared), { code: 'INVALID_INPUT' })
    await assert.rejects(encode(shared), { code: 'INVALID_INPUT' })
})

test('standard framing includes the end marker and pads a partial final frame', () => {
    const pcm = tone(rate24k, 3).subarray(0, -2)
    const silk = encodeSync(pcm, { tencentHeader: false })
    assert.equal(silk.subarray(0, 9).toString(), '#!SILK_V3')
    assert.equal(silk.readUInt16LE(silk.length - 2), 0xffff)
    assert.equal(getDuration(silk), 60)
    assert.equal(decodeSync(silk).length, pcm.length + 2)
    assert.throws(() => getDuration(silk.subarray(0, -2)), { code: 'MISSING_TRAILER' })
})

test('async encoding snapshots the input and lets the event loop service other work', async () => {
    const pcm = noise(rate24k, 2250)
    const original = Buffer.from(pcm)
    const options: EncodeOptions = { bitRate: 64000, complexity: 2 }
    let finished = false
    const pending = encode(pcm, options).then(result => {
        finished = true
        return result
    })

    pcm.fill(0)
    await setImmediate()
    assert.equal(finished, false)
    const silk = await pending
    assert.deepEqual(silk, encodeSync(original, options))
    assert.equal(getDuration(silk), 45000)
})

function nextRandom(state: { value: number }): number {
    state.value = (Math.imul(1664525, state.value) + 1013904223) >>> 0
    return state.value
}

function randomBytes(state: { value: number }, length: number): Buffer {
    const output = Buffer.allocUnsafe(length)
    for (let i = 0; i < length; i++) {
        output[i] = nextRandom(state) >>> 24
    }
    return output
}

function assertErrorCode(error: unknown, expected: string): void {
    assert.ok(error instanceof Error && 'code' in error)
    assert.equal((error as { code: unknown }).code, expected)
}

test('malformed, oversized, zero-length, and fuzzed SILK streams report structured errors', async () => {
    const standardHeader = Buffer.from('#!SILK_V3')
    const valid = encodeSync(tone(rate24k, 3))
    const headerLen = tencentHeader.length

    const oversized = Buffer.alloc(headerLen + 2 + 1025)
    tencentHeader.copy(oversized)
    oversized.writeUInt16LE(1025, headerLen)

    const trailingStandard = Buffer.concat([
        encodeSync(tone(rate24k, 1), { tencentHeader: false }),
        Buffer.from([0x00]),
    ])
    const emptyStandard = Buffer.concat([standardHeader, Buffer.from([0xff, 0xff])])

    const expectedErrors: readonly (readonly [Buffer, string])[] = [
        [oversized, 'PACKET_TOO_LARGE'],
        [trailingStandard, 'TRAILING_DATA'],
        [standardHeader, 'MISSING_TRAILER'],
        [emptyStandard, 'EMPTY_STREAM'],
    ]
    for (const [input, code] of expectedErrors) {
        assert.throws(() => getDuration(input), { code })
        assert.throws(() => decodeSync(input), { code })
        await assert.rejects(decode(input), { code })
    }

    // Consecutive zero-length packets preserve timeline under loss concealment.
    const zeroBurst = Buffer.alloc(headerLen + 16 * 2)
    tencentHeader.copy(zeroBurst)
    assert.equal(getDuration(zeroBurst), 320)
    const concealed = await decode(zeroBurst, { sampleRate: 48000, lossConcealment: true })
    assert.equal(concealed.byteLength, 16 * (48000 / 50) * 2)
    assert.deepEqual(concealed, decodeSync(zeroBurst, { sampleRate: 48000, lossConcealment: true }))
    assert.throws(() => decodeSync(zeroBurst, { lossConcealment: false }), { code: 'MISSING_PACKET' })
    await assert.rejects(decode(zeroBurst, { lossConcealment: false }), { code: 'MISSING_PACKET' })

    // Deterministic fuzz payloads (boundary bytes, random payloads up to 1024 bytes, and stream mutations).
    const rng = { value: 0x51a7c0de }
    const fuzzPayloads: Buffer[] = []
    for (const len of [1, 4, 64, 512, 1024]) {
        fuzzPayloads.push(Buffer.alloc(len, 0x00))
        fuzzPayloads.push(Buffer.alloc(len, 0xff))
        fuzzPayloads.push(randomBytes(rng, len))
    }
    const fuzzStreams: Buffer[] = fuzzPayloads.map(payload => {
        const lengthPrefix = Buffer.allocUnsafe(2)
        lengthPrefix.writeUInt16LE(payload.length, 0)
        return Buffer.concat([tencentHeader, lengthPrefix, payload])
    })
    for (let i = 0; i < 32; i++) {
        const mutated = Buffer.from(valid)
        const pos = headerLen + (nextRandom(rng) % (mutated.length - headerLen))
        mutated[pos] = (mutated[pos]! ^ ((nextRandom(rng) >>> 24) | 1)) & 0xff
        fuzzStreams.push(mutated)
    }

    let rejected = 0
    const frameBytes = (rate24k / 50) * 2
    const allowedCodes = new Set([
        'CORRUPT_PACKET',
        'TRUNCATED_LENGTH',
        'TRUNCATED_PACKET',
        'PACKET_TOO_LARGE',
        'TRAILING_DATA',
    ])
    for (const stream of fuzzStreams) {
        let syncPcm: Buffer | undefined
        try {
            syncPcm = decodeSync(stream)
        } catch (error: unknown) {
            assert.ok(error instanceof Error && 'code' in error)
            const code = (error as { code: string }).code
            assert.ok(allowedCodes.has(code), `Unexpected error code: ${code}`)
            await assert.rejects(decode(stream), { code })
            rejected++
            continue
        }
        assert.ok(syncPcm.byteLength > 0 && syncPcm.byteLength % frameBytes === 0)
        const asyncPcm = await decode(stream)
        assert.deepEqual(asyncPcm, syncPcm)
        assert.equal(getDuration(stream), (syncPcm.byteLength / frameBytes) * 20)
    }
    assert.ok(rejected > 10)
})

test('extreme sample rates, bit rates, options, and PCM amplitudes round-trip cleanly', async () => {
    const allRates = [8000, 12000, 16000, 24000, 32000, 44100, 48000] as const
    for (const [index, sampleRate] of allRates.entries()) {
        const frameSamples = sampleRate / 50
        const pcm = Buffer.allocUnsafe(frameSamples * 3 * 2)
        for (let i = 0; i < frameSamples * 3; i++) {
            pcm.writeInt16LE(i % 2 === 0 ? -32768 : 32767, i * 2)
        }
        const encodeOptions: EncodeOptions = {
            sampleRate,
            bitRate: index % 2 === 0 ? 5000 : 100000,
            maxInternalSampleRate: index % 2 === 0 ? 8000 : 24000,
            complexity: index % 2 === 0 ? 0 : 2,
            useDtx: index === 0,
            useInBandFec: index % 2 === 1,
            packetLossPercentage: index % 2 === 1 ? 100 : 0,
            tencentHeader: index % 2 === 0,
        }
        const silk = await encode(pcm, encodeOptions)
        assert.deepEqual(silk, encodeSync(pcm, encodeOptions))
        assert.equal(getDuration(silk), 60)

        const decodeRate = sampleRate === 8000 ? 48000 : sampleRate === 48000 ? 8000 : 44100
        const decoded = await decode(silk, { sampleRate: decodeRate })
        assert.deepEqual(decoded, decodeSync(silk, { sampleRate: decodeRate }))
        assert.equal(decoded.byteLength, 3 * (decodeRate / 50) * 2)
    }

    const pcm = tone(rate24k, 1)
    const invalidEncodeOptions: readonly EncodeOptions[] = [
        { bitRate: 4999 },
        { bitRate: 100001 },
        { bitRate: Number.POSITIVE_INFINITY },
        { sampleRate: 22050 as NonNullable<EncodeOptions['sampleRate']> },
        { maxInternalSampleRate: 48000 as NonNullable<EncodeOptions['maxInternalSampleRate']> },
        { complexity: 3 as NonNullable<EncodeOptions['complexity']> },
        { packetLossPercentage: -1 },
    ]
    for (const options of invalidEncodeOptions) {
        assert.throws(() => encodeSync(pcm, options), { code: 'INVALID_OPTION' })
        await assert.rejects(encode(pcm, options), { code: 'INVALID_OPTION' })
    }
    const silk = encodeSync(pcm)
    const invalidDecode: DecodeOptions = { sampleRate: 11025 as NonNullable<DecodeOptions['sampleRate']> }
    assert.throws(() => decodeSync(silk, invalidDecode), { code: 'INVALID_OPTION' })
    await assert.rejects(decode(silk, invalidDecode), { code: 'INVALID_OPTION' })
})

test('concurrent Promise.all encode and decode calls stay isolated and deterministic', async () => {
    const rates = [8000, 16000, 24000, 44100, 48000] as const
    const bitRates = [5000, 24000, 64000, 100000] as const
    const complexities = [0, 1, 2] as const

    const tasks = Array.from({ length: 24 }, (_, index) => {
        const sampleRate = rates[index % rates.length]!
        const encodeOptions: EncodeOptions = {
            sampleRate,
            bitRate: bitRates[index % bitRates.length]!,
            complexity: complexities[index % complexities.length]!,
            useInBandFec: index % 2 === 1,
            packetLossPercentage: index % 2 === 1 ? 20 : 0,
            tencentHeader: index % 2 === 0,
        }
        const pcm = index % 2 === 0 ? tone(sampleRate, 6) : noise(sampleRate, 6)
        const expectedSilk = encodeSync(pcm, encodeOptions)
        const expectedPcm = decodeSync(expectedSilk, { sampleRate })
        return { pcm, encodeOptions, sampleRate, expectedSilk, expectedPcm }
    })

    const badStream = Buffer.from('not-silk')
    const [encoded, decoded, rejected] = await Promise.all([
        Promise.all(tasks.map(task => encode(task.pcm, task.encodeOptions))),
        Promise.all(tasks.map(task => decode(task.expectedSilk, { sampleRate: task.sampleRate }))),
        Promise.allSettled([
            decode(badStream),
            encode(Buffer.alloc(0)),
            encode(Buffer.alloc(10), { sampleRate: 24000 }),
        ]),
    ])

    for (const [index, task] of tasks.entries()) {
        assert.deepEqual(encoded[index], task.expectedSilk)
        assert.deepEqual(decoded[index], task.expectedPcm)
    }
    const expectedCodes = ['INVALID_HEADER', 'EMPTY_PCM', 'PCM_TOO_SHORT'] as const
    for (const [index, result] of rejected.entries()) {
        assert.equal(result.status, 'rejected')
        assertErrorCode(result.reason, expectedCodes[index]!)
    }
})
