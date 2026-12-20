import assert from 'node:assert/strict'
import { test } from 'node:test'
import { decodeSync, encodeSync, pcmToWav, SilkEncoder, wavToPcm } from 'silkr'

const pcm = Buffer.alloc(960)
for (let i = 0; i < 480; i++) pcm.writeInt16LE(Math.round(18000 * Math.sin(i / 7)), i * 2)
const wav = pcmToWav(pcm, 24000)

test('all byte paths use intrinsic lengths and offsets', () => {
    const input = new Uint8Array(pcm)
    Object.defineProperty(input.buffer, 'byteLength', { value: 0 })
    Object.defineProperty(input, 'byteOffset', { value: 1024 })
    Object.defineProperty(input, 'byteLength', { value: 7 })
    const encoder = new SilkEncoder()
    assert.deepEqual(pcmToWav(input, 24000), wav)
    assert.deepEqual(Buffer.concat([...encoder.write(input), encoder.finish()]), encodeSync(pcm))
})

function riff(...chunks: Buffer[]): Buffer {
    const result = Buffer.concat([wav.subarray(0, 12), ...chunks])
    result.writeUInt32LE(result.length - 8, 4)
    return result
}

test('PCM WAV with odd unknown chunks survives a real SILK round trip', () => {
    const junk = Buffer.from('JUNK\x03\x00\x00\x00abc\x00')
    const file = riff(junk, wav.subarray(12, 36), junk, wav.subarray(36), junk)
    const { pcm: samples, sampleRate } = wavToPcm(file)
    assert.equal(sampleRate, 24000)
    assert.deepEqual(samples, pcm)
    const restored = decodeSync(encodeSync(samples, { sampleRate }), { sampleRate })
    assert.equal(restored.length, pcm.length)
    assert.deepEqual(wavToPcm(pcmToWav(restored, sampleRate)).pcm, restored)
    for (const rate of [8000, 12000, 16000, 24000, 32000, 44100, 48000] as const) {
        assert.deepEqual(wavToPcm(pcmToWav(pcm, rate)), { sampleRate: rate, pcm })
    }
})

test('malformed sizes, missing padding and unsupported formats are rejected', () => {
    const fmt = wav.subarray(12, 36)
    const data = wav.subarray(36)
    for (const input of [wav.subarray(0, 9), wav.subarray(0, -1), riff(fmt), riff(data),
        riff(fmt, fmt, data), riff(fmt, data, data), riff(fmt, data, Buffer.alloc(7)),
        riff(fmt, data, Buffer.from('JUNK\x01\x00\x00\x00x')), riff(fmt, data.subarray(0, -1))]) {
        assert.throws(() => wavToPcm(input), { code: 'INVALID_WAV' })
    }
    for (const [offset, value, code] of [
        [0, 0, 'INVALID_WAV'], [8, 0, 'INVALID_WAV'], [20, 3, 'UNSUPPORTED_WAV'],
        [22, 2, 'UNSUPPORTED_WAV'], [24, 22050, 'UNSUPPORTED_WAV'], [28, 0, 'INVALID_WAV'],
        [32, 1, 'INVALID_WAV'], [34, 8, 'UNSUPPORTED_WAV'], [40, 959, 'INVALID_WAV'],
    ] as const) {
        const broken = Buffer.from(wav)
        broken.writeUInt16LE(value, offset)
        assert.throws(() => wavToPcm(broken), { code })
    }
    const huge = Buffer.from(wav)
    huge.writeUInt32LE(0xffffffff, 40)
    assert.throws(() => wavToPcm(huge), { code: 'INVALID_WAV' })
    assert.throws(() => pcmToWav(pcm.subarray(1), 24000), { code: 'INCOMPLETE_SAMPLE' })
})
