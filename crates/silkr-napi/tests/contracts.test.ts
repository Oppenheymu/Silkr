import assert from 'node:assert/strict'
import { test } from 'node:test'
import { decode, decodeSync, encode, encodeSync, getDuration, inspect, isSilkrError,
    type AsyncEncodeOptions, type AsyncDecodeOptions, type SilkEncoder, type SilkDecoder,
    type SilkrErrorCode } from 'silkr'

type MustBeFalse<T extends false> = T
export type SyncSignalChecks = [
    MustBeFalse<AsyncEncodeOptions extends Parameters<typeof encodeSync>[1] ? true : false>,
    MustBeFalse<AsyncDecodeOptions extends Parameters<typeof decodeSync>[1] ? true : false>,
    MustBeFalse<AsyncEncodeOptions extends ConstructorParameters<typeof SilkEncoder>[0] ? true : false>,
    MustBeFalse<AsyncDecodeOptions extends ConstructorParameters<typeof SilkDecoder>[0] ? true : false>,
]

const pcm = Buffer.alloc(960 * 5, 41)

test('invalid options and inputs have public codes before native conversion', async () => {
    const silk = encodeSync(pcm)
    for (const [sync, asyncFn, input, specific] of [
        [encodeSync, encode, pcm, [{ bitRate: '24000' }, { useDtx: 1 }, { bitRate: null }, { complexity: false }]],
        [decodeSync, decode, silk, [{ lossConcealment: null }, { lossConcealment: 1 }]],
    ] as const) {
        for (const options of [true, 0, null, 'x', [], { signal: null }, { sampleRate: NaN },
            { maxInputBytes: -1 }, { maxDurationMs: Infinity }, { maxOutputBytes: 2 ** 53 },
            { sampleRate: 24001 }, { sampleRate: '24000' }, { sampleRate: 24000.5 }, ...specific]) {
            assert.throws(() => Reflect.apply(sync, undefined, [input, options]), { code: 'INVALID_OPTION' })
            await assert.rejects(Reflect.apply(asyncFn, undefined, [input, options]), { code: 'INVALID_OPTION' })
        }
        assert.throws(() => Reflect.apply(sync, undefined, [input, { signal: new AbortController().signal }]),
            { code: 'INVALID_OPTION' })
        const detached = new Uint8Array(10)
        structuredClone(detached, { transfer: [detached.buffer] })
        for (const bad of [detached, new Uint8Array(new SharedArrayBuffer(16)), new Int16Array(8),
            new DataView(new ArrayBuffer(16)), null, {}]) {
            assert.throws(() => Reflect.apply(sync, undefined, [bad]), { code: 'INVALID_INPUT' })
            await assert.rejects(Reflect.apply(asyncFn, undefined, [bad]), { code: 'INVALID_INPUT' })
        }
    }
    const options = { sampleRate: 24000, get futureOption(): never { throw new Error('unknown key') } } as const
    const padded = Buffer.concat([Buffer.alloc(13), pcm, Buffer.alloc(9)])
    assert.deepEqual(await encode(padded.subarray(13, 13 + pcm.length), options), silk)
    const source = new Uint8Array(silk)
    const pending = decode(source)
    structuredClone(source, { transfer: [source.buffer] })
    assert.deepEqual(await pending, decodeSync(silk))
})

test('typed error guard distinguishes public codes', () => {
    for (const code of [
        'INVALID_OPTION', 'INVALID_INPUT', 'EMPTY_PCM', 'INCOMPLETE_SAMPLE', 'PCM_TOO_SHORT',
        'INVALID_HEADER', 'EMPTY_STREAM', 'MISSING_TRAILER', 'TRAILING_DATA', 'TRUNCATED_LENGTH',
        'PACKET_TOO_LARGE', 'TRUNCATED_PACKET', 'CORRUPT_PACKET', 'MISSING_PACKET', 'DURATION_OVERFLOW',
        'CODEC_ERROR', 'LIMIT_EXCEEDED', 'ALLOCATION_FAILED', 'ABORTED', 'INVALID_WAV', 'UNSUPPORTED_WAV', 'INVALID_STATE',
    ] satisfies SilkrErrorCode[]) {
        assert.ok(isSilkrError(Object.assign(new Error(), { code })))
    }
    assert.ok(!isSilkrError({ code: 'EMPTY_PCM' }))
    assert.ok(!isSilkrError(Object.assign(new Error(), { code: 'NumberExpected' })))
    assert.throws(() => encodeSync(Buffer.alloc(0)), error => isSilkrError(error) && error.code === 'EMPTY_PCM')
})

test('budgets include headers, trailers, padded frames and PLC, and stay isolated', async () => {
    const input = pcm.subarray(0, -2)
    const silk = encodeSync(input, { tencentHeader: false })
    const missing = Buffer.concat([Buffer.from('\x02#!SILK_V3'), Buffer.alloc(100)])
    for (const [source, result, sync, run, ms] of [
        [input, silk, encodeSync, encode, 100],
        [silk, decodeSync(silk), decodeSync, decode, 100],
        [missing, decodeSync(missing), decodeSync, decode, 1000],
    ] as const) {
        const limits = { tencentHeader: false, maxInputBytes: source.length, maxOutputBytes: result.length, maxDurationMs: ms }
        assert.deepEqual(sync(source, limits), result)
        await Promise.all(['maxInputBytes', 'maxOutputBytes', 'maxDurationMs'].map(async key => {
            const value = key === 'maxInputBytes' ? source.length : key === 'maxOutputBytes' ? result.length : ms
            const below = { ...limits, [key]: value - 1 }
            assert.throws(() => sync(source, below), { code: 'LIMIT_EXCEEDED' })
            await Promise.all([
                assert.rejects(run(source, below), { code: 'LIMIT_EXCEEDED' }),
                run(source, limits).then(actual => assert.deepEqual(actual, result)),
            ])
        }))
    }
})

test('inspection reports observed rates, missing frames and actual LBRR', () => {
    const header = Buffer.from('\x02#!SILK_V3')
    const missing = Buffer.concat([header, Buffer.alloc(4)])
    assert.deepEqual(inspect(missing), {
        container: 'tencent', durationMs: 40, packetCount: 2, frameCount: 2, emptyPacketCount: 2,
        internalSampleRates: [], rateChanges: 0, lbrrDelayOnePackets: 0, lbrrDelayTwoPackets: 0,
    })
    const low = encodeSync(Buffer.alloc(320), { sampleRate: 8000 })
    const high = encodeSync(Buffer.alloc(960), { bitRate: 48000 })
    const mixed = Buffer.concat([low, Buffer.alloc(2), high.subarray(header.length), low.subarray(header.length)])
    const info = inspect(mixed)
    assert.deepEqual(info.internalSampleRates, [8000, 24000])
    assert.equal(info.rateChanges, 2)
    assert.equal(info.durationMs, getDuration(mixed))
    assert.equal(info.emptyPacketCount, 1)
    const tone = Buffer.alloc(960 * 60)
    for (let i = 0; i < tone.length / 2; i++) tone.writeInt16LE(Math.round(16000 * Math.sin(i * 0.08)), i * 2)
    const fec = inspect(encodeSync(tone, { tencentHeader: false, useInBandFec: true, packetLossPercentage: 20, bitRate: 48000 }))
    assert.equal(fec.container, 'standard')
    assert.ok(fec.lbrrDelayOnePackets + fec.lbrrDelayTwoPackets > 0)
    assert.throws(() => inspect(header), { code: 'EMPTY_STREAM' })
    assert.throws(() => inspect(high.subarray(0, -1)), { code: 'TRUNCATED_PACKET' })
})
