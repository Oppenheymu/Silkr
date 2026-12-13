'use strict'

const { bytes, failure } = require('./validation.cjs')
const rates = new Set([8000, 12000, 16000, 24000, 32000, 44100, 48000])

function invalid(message) {
  throw failure('INVALID_WAV', message)
}

function readFormat(fmt) {
  if (fmt.length < 16) invalid('Truncated fmt chunk')
  if (fmt.readUInt16LE(0) !== 1 || fmt.readUInt16LE(2) !== 1 || fmt.readUInt16LE(14) !== 16) {
    throw failure('UNSUPPORTED_WAV', 'Expected mono 16-bit integer PCM')
  }
  if (fmt.length !== 16 && (fmt.length !== 18 || fmt.readUInt16LE(16) !== 0)) {
    throw failure('UNSUPPORTED_WAV', 'Unsupported PCM extension')
  }
  const rate = fmt.readUInt32LE(4)
  if (!rates.has(rate)) throw failure('UNSUPPORTED_WAV', 'Unsupported sample rate')
  if (fmt.readUInt32LE(8) !== rate * 2 || fmt.readUInt16LE(12) !== 2) {
    invalid('Inconsistent PCM byte rate or block alignment')
  }
  return rate
}

function wavToPcm(input) {
  const wav = bytes(input)
  if (wav.length < 12 || wav.toString('latin1', 0, 4) !== 'RIFF' ||
    wav.toString('latin1', 8, 12) !== 'WAVE' || wav.readUInt32LE(4) !== wav.length - 8) {
    invalid('Invalid RIFF/WAVE header or size')
  }
  let sampleRate, pcm
  for (let pos = 12; pos < wav.length;) {
    if (wav.length - pos < 8) invalid('Truncated chunk header')
    const tag = wav.toString('latin1', pos, pos + 4)
    const length = wav.readUInt32LE(pos + 4)
    const start = pos + 8
    const end = start + length
    pos = end + (length & 1)
    if (pos > wav.length) invalid('Truncated chunk data or padding')
    if (tag === 'fmt ') {
      if (sampleRate !== undefined) invalid('Duplicate fmt chunk')
      sampleRate = readFormat(wav.subarray(start, end))
    } else if (tag === 'data') {
      if (pcm || sampleRate === undefined || length === 0 || length % 2 !== 0) {
        invalid('Expected one aligned, nonempty data chunk after fmt')
      }
      pcm = wav.subarray(start, end)
    }
  }
  if (!pcm) invalid('Missing PCM data')
  return { pcm, sampleRate }
}

function pcmToWav(input, sampleRate) {
  const pcm = bytes(input)
  if (!rates.has(sampleRate)) throw failure('INVALID_OPTION', 'Invalid sampleRate')
  if (!pcm.length) throw failure('EMPTY_PCM', 'The PCM input is empty')
  if (pcm.length % 2) throw failure('INCOMPLETE_SAMPLE', 'Expected complete 16-bit PCM samples')
  if (pcm.length > 0xffffffff - 36) throw failure('LIMIT_EXCEEDED', 'RIFF size exceeds 32 bits')
  let wav
  try {
    wav = Buffer.alloc(44 + pcm.length)
  } catch {
    throw failure('ALLOCATION_FAILED', 'Could not allocate WAV output')
  }
  wav.write('RIFF')
  wav.writeUInt32LE(36 + pcm.length, 4)
  wav.write('WAVEfmt ', 8)
  wav.writeUInt32LE(16, 16)
  wav.writeUInt16LE(1, 20)
  wav.writeUInt16LE(1, 22)
  wav.writeUInt32LE(sampleRate, 24)
  wav.writeUInt32LE(sampleRate * 2, 28)
  wav.writeUInt16LE(2, 32)
  wav.writeUInt16LE(16, 34)
  wav.write('data', 36)
  wav.writeUInt32LE(pcm.length, 40)
  pcm.copy(wav, 44)
  return wav
}

module.exports = { wavToPcm, pcmToWav }
