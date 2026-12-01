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
