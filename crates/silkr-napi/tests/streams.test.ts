import assert from 'node:assert/strict'
import { test } from 'node:test'
import { SilkEncoder, SilkDecoder, encodeStream, decodeStream, encodeSync, decodeSync, inspect } from 'silkr'

function* chunks(data: Buffer, size: number): Generator<Uint8Array> {
    for (let i = 0; i < data.length; i += size) yield data.subarray(i, i + size)
}

function through(codec: SilkEncoder | SilkDecoder, data: Buffer, size: number): Buffer {
    const result: Buffer[] = []
    for (const part of chunks(data, size)) result.push(...codec.write(part))
    result.push(codec.finish())
    return Buffer.concat(result)
}

async function collect(source: AsyncIterable<Buffer>): Promise<Buffer> {
    const result: Buffer[] = []
    for await (const block of source) result.push(block)
    return Buffer.concat(result)
}

test('split samples, lengths, headers, packet bodies and partial tails match whole input', async () => {
    for (const sampleRate of [8000, 12000, 16000, 24000, 32000, 44100, 48000] as const) {
        const pcm = Buffer.alloc(sampleRate / 25 * 6 + 14)
        for (let i = 0; i < pcm.length; i++) pcm[i] = (i * 91 + 67) % 256
        for (const tencentHeader of [true, false]) {
            const options = { sampleRate, tencentHeader }
            const silk = encodeSync(pcm, options)
            const decoded = decodeSync(silk, options)
            assert.deepEqual(through(new SilkEncoder(options), pcm, 1), silk)
            assert.deepEqual(through(new SilkDecoder(options), silk, 1), decoded)
            assert.deepEqual(await collect(encodeStream(chunks(pcm, 119), options)), silk)
            assert.deepEqual(await collect(decodeStream(chunks(silk, 7), options)), decoded)
        }
    }
})

test('DTX, PLC, multi-frame packets, shortened final packets and exact cumulative limits', () => {
    const pcm = Buffer.alloc(960 * 81 + 2)
    pcm.fill(61, 0, 4800)
    for (const framesPerPacket of [1, 2, 3, 4, 5] as const) {
        for (const tencentHeader of [true, false]) {
            const options = { framesPerPacket, useDtx: true, tencentHeader }
            const silk = through(new SilkEncoder(options), pcm, pcm.length)
            const info = inspect(silk)
            assert.equal(info.frameCount, 82)
            assert.ok(info.emptyPacketCount > 0)
            const limits = { maxInputBytes: pcm.length, maxOutputBytes: silk.length, maxDurationMs: 1640 }
            assert.deepEqual(through(new SilkEncoder({ ...options, ...limits }), pcm, 373), silk)
            const decodeLimits = { maxInputBytes: silk.length, maxOutputBytes: 960 * 82, maxDurationMs: 1640 }
            assert.deepEqual(through(new SilkDecoder(decodeLimits), silk, 3), decodeSync(silk))
            assert.throws(() => through(new SilkDecoder({ lossConcealment: false }), silk, 2), { code: 'MISSING_PACKET' })
            for (const key of ['maxInputBytes', 'maxOutputBytes', 'maxDurationMs'] as const) {
                assert.throws(() => through(new SilkEncoder({ ...options, [key]: limits[key] - 1 }), pcm, 777),
                    { code: 'LIMIT_EXCEEDED' })
                assert.throws(() => through(new SilkDecoder({ [key]: decodeLimits[key] - 1 }), silk, 13),
                    { code: 'LIMIT_EXCEEDED' })
            }
        }
    }
})

test('flush keeps incomplete samples and reset starts an independent stream', () => {
    const encoder = new SilkEncoder({ framesPerPacket: 3 })
    const decoder = new SilkDecoder()
    assert.deepEqual([...encoder.write(Buffer.alloc(961))], [])
    const first = encoder.flush()
    assert.equal(inspect(first).frameCount, 1)
    assert.deepEqual([...decoder.write(first.subarray(0, 4))], [])
    assert.equal(decoder.flush().length, 0)
    assert.deepEqual([...encoder.write(Buffer.alloc(959))], [])
    const last = encoder.finish()
    const rest = Buffer.concat([first.subarray(4), last])
    assert.equal(through(decoder, rest, 1).length, 1920)
    assert.throws(() => encoder.finish(), { code: 'INVALID_STATE' })
    assert.throws(() => decoder.flush(), { code: 'INVALID_STATE' })
    encoder.reset()
    assert.deepEqual(through(encoder, Buffer.alloc(960), 5), encodeSync(Buffer.alloc(960)))
    encoder.reset()
    assert.throws(() => through(encoder, Buffer.alloc(961), 7), { code: 'INCOMPLETE_SAMPLE' })
    assert.throws(() => encoder.flush(), { code: 'INVALID_STATE' })
    encoder.reset()
    assert.throws(() => through(encoder, Buffer.alloc(2), 1), { code: 'PCM_TOO_SHORT' })
    encoder.reset()
    assert.throws(() => encoder.finish(), { code: 'EMPTY_PCM' })
    decoder.reset()
    assert.throws(() => through(decoder, Buffer.from('invalid'), 1), { code: 'INVALID_HEADER' })
    decoder.reset()
    assert.equal(through(decoder, first, 1).length, 960)
})

test('malformed streams have the same errors across chunk boundaries', () => {
    const lost = Buffer.concat([Buffer.from('\x02#!SILK_V3'), Buffer.alloc(2)])
    for (const limit of [{ maxOutputBytes: 0 }, { maxDurationMs: 0 }]) {
        const options = { ...limit, lossConcealment: false }
        assert.throws(() => decodeSync(lost, options), { code: 'MISSING_PACKET' })
        assert.throws(() => through(new SilkDecoder(options), lost, 1), { code: 'MISSING_PACKET' })
    }
    const silk = encodeSync(Buffer.alloc(960), { tencentHeader: false })
    const header = silk.subarray(0, 9)
    for (const [input, code] of [
        [silk.subarray(0, -2), 'MISSING_TRAILER'],
        [silk.subarray(0, -1), 'TRUNCATED_LENGTH'],
        [silk.subarray(0, -3), 'TRUNCATED_PACKET'],
        [Buffer.concat([silk, Buffer.alloc(1)]), 'TRAILING_DATA'],
        [Buffer.concat([header, Buffer.from([1, 4])]), 'PACKET_TOO_LARGE'],
        [Buffer.concat([header, Buffer.from([255, 255])]), 'EMPTY_STREAM'],
        [Buffer.concat([header, Buffer.from([1, 0, 0])]), 'CORRUPT_PACKET'],
    ] as const) {
        assert.throws(() => decodeSync(input), { code })
        for (const size of [1, 2, input.length]) {
            assert.throws(() => through(new SilkDecoder(), input, size), { code })
        }
    }
})

test('pull iterators apply backpressure and close on abandoned input', async () => {
    const encoder = new SilkEncoder()
    const pending = encoder.write(Buffer.alloc(9600))
    assert.equal(pending.next().done, false)
    assert.throws(() => encoder.reset(), { code: 'INVALID_STATE' })
    pending.return()
    assert.throws(() => encoder.finish(), { code: 'INVALID_STATE' })
    let reads = 0
    let closed = false
    async function* source() {
        try {
            while (true) {
                reads++
                yield Buffer.alloc(960)
            }
        } finally {
            closed = true
        }
    }
    const stream = encodeStream(source())
    await stream.next()
    assert.equal(reads, 1)
    await stream.return()
    assert.ok(closed)
})
