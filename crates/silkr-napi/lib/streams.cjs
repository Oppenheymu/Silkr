'use strict'

const native = require('./native.cjs')
const { bytes, failure, normalize, viewArguments } = require('./validation.cjs')

const standard = Buffer.from('#!SILK_V3')
const tencent = Buffer.from('\x02#!SILK_V3')
const empty = Buffer.alloc(0)

function check(value, max, key) {
  if (!Number.isSafeInteger(value) || value > max) throw failure('LIMIT_EXCEEDED', 'Exceeded ' + key)
}

class PacketStream {
  constructor(options, encoding) {
    this.options = normalize(options, encoding).values
    this.frameBytes = (this.options.sampleRate ?? 24000) / 50 * 2
  }

  reset() {
    if (this.busy) throw failure('INVALID_STATE', 'Finish consuming the current chunk first')
    this.close()
    this.used = this.input = this.output = this.duration = 0
    this.start()
  }

  close() {
    this.codec?.close()
    this.codec = undefined
    this.buffer = undefined
  }

  ready() {
    if (!this.codec || this.busy) throw failure('INVALID_STATE', 'Stream is closed or busy')
  }

  charge(frames, length) {
    check(this.duration + frames * 20, this.options.maxDurationMs, 'maxDurationMs')
    check(this.output + length, this.options.maxOutputBytes, 'maxOutputBytes')
    this.duration += frames * 20
    this.output += length
  }

  // Pull one packet at a time. Early iterator return discards codec history.
  *write(chunk) {
    this.ready()
    this.busy = true
    let complete = false
    try {
      const source = bytes(chunk)
      this.input += source.length
      check(this.input, this.options.maxInputBytes, 'maxInputBytes')
      let pos = 0
      while (pos < source.length) {
        if (this.ended) throw failure('TRAILING_DATA', 'Unexpected data after end marker')
        const take = Math.min(source.length - pos, this.need - this.used)
        source.copy(this.buffer, this.used, pos, pos + take)
        this.used += take
        pos += take
        if (this.used === this.need) {
          const output = this.consume()
          this.used = 0
          if (output.length) {
            yield output
            if (!this.codec) throw failure('INVALID_STATE', 'Stream was closed')
          }
        }
      }
      complete = true
    } finally {
      this.busy = false
      if (!complete) this.close()
    }
  }

  flush() {
    this.ready()
    try {
      return this.drain(false)
    } catch (error) {
      this.close()
      throw error
    }
  }

  finish() {
    this.ready()
    try {
      return this.drain(true)
    } finally {
      this.close()
    }
  }
}

class SilkEncoder extends PacketStream {
  constructor(options) {
    super(options, true)
    const frames = options?.framesPerPacket
    if (frames !== undefined && (!Number.isInteger(frames) || frames < 1 || frames > 5)) {
      throw failure('INVALID_OPTION', 'Invalid framesPerPacket')
    }
    this.frames = frames ?? 1
    this.reset()
  }

  start() {
    this.codec = new native.PacketEncoder(this.options, this.frames)
    this.need = this.frameBytes * this.frames
    this.buffer = Buffer.alloc(this.need)
    this.header = this.options.tencentHeader === false ? standard : tencent
  }

  consume() {
    const frames = this.used / this.frameBytes
    this.charge(frames, this.header.length + 2)
    const payload = this.codec.encode(...viewArguments(this.buffer.subarray(0, this.used)))
    const length = payload.length ? payload.length : 2 * (frames - 1)
    this.charge(0, length)
    const output = Buffer.alloc(this.header.length + 2 + length)
    this.header.copy(output)
    output.writeUInt16LE(payload.length, this.header.length)
    payload.copy(output, this.header.length + 2)
    this.header = empty
    return output
  }

  drain(final) {
    if (final) {
      if (!this.input) throw failure('EMPTY_PCM', 'The PCM input is empty')
      if (this.input % 2) throw failure('INCOMPLETE_SAMPLE', 'Expected complete 16-bit PCM samples')
      if (this.input < this.frameBytes) throw failure('PCM_TOO_SHORT', 'Expected at least 20 ms of PCM')
    }
    const available = this.used
    const frames = final ? Math.ceil(available / this.frameBytes) : Math.floor(available / this.frameBytes)
    this.used = frames * this.frameBytes
    if (final && this.used > available) this.buffer.fill(0, available, this.used)
    const packet = frames ? this.consume() : empty
    if (!final) {
      this.buffer.copyWithin(0, this.used, available)
      this.used = available - this.used
    }
    if (final && this.options.tencentHeader === false) {
      this.charge(0, 2)
      return Buffer.concat([packet, Buffer.from([255, 255])])
    }
    return packet
  }
}

class SilkDecoder extends PacketStream {
  constructor(options) {
    super(options, false)
    this.reset()
  }

  start() {
    this.codec = new native.PacketDecoder(this.options)
    this.buffer = Buffer.alloc(1024)
    this.ended = false
    this.header = undefined
    this.need = 1
    this.prefix = false
  }

  consume() {
    if (!this.header) {
      if (this.need === 1) {
        this.expected = this.buffer[0] === 2 ? tencent : standard
        if (this.buffer[0] !== this.expected[0]) throw failure('INVALID_HEADER', 'Invalid SILK header')
        this.need = this.expected.length - 1
        return empty
      }
      if (!this.buffer.subarray(0, this.need).equals(this.expected.subarray(1))) {
        throw failure('INVALID_HEADER', 'Invalid SILK header')
      }
      this.header = this.expected
      this.offset = this.header.length
      this.prefix = true
      this.need = 2
      return empty
    }
    if (this.prefix) {
      this.need = this.buffer.readUInt16LE()
      if (this.need === 0xffff) {
        this.ended = true
        return empty
      }
      if (this.need > this.buffer.length) throw failure('PACKET_TOO_LARGE', 'SILK packet exceeds 1024 bytes')
      this.prefix = false
      if (this.need) return empty
    }
    const args = viewArguments(this.buffer.subarray(0, this.need))
    if (!this.need && this.options.lossConcealment === false) {
      throw failure('MISSING_PACKET', 'Missing SILK packet at byte ' + this.offset)
    }
    const { maxDurationMs, maxOutputBytes } = this.options
    const bounded = this.duration + 100 > maxDurationMs || this.output + this.frameBytes * 5 > maxOutputBytes
    if (bounded) {
      const frames = native.countFrames(...args, this.offset)
      this.charge(frames, this.frameBytes * frames)
    }
    const output = this.codec.decode(this.offset, ...args)
    if (!bounded) this.charge(output.length / this.frameBytes, output.length)
    this.offset += 2 + this.need
    this.need = 2
    this.prefix = true
    return output
  }

  drain(final) {
    if (!final) return empty
    if (!this.header) throw failure('INVALID_HEADER', 'Invalid SILK header')
    if (!this.prefix) throw failure('TRUNCATED_PACKET', 'Truncated SILK payload')
    if (this.used) throw failure('TRUNCATED_LENGTH', 'Truncated packet length')
    if (!this.ended && this.header === standard) throw failure('MISSING_TRAILER', 'Missing standard trailer')
    if (!this.output) throw failure('EMPTY_STREAM', 'The SILK stream contains no packets')
    return empty
  }
}

async function* transform(codec, source) {
  try {
    for await (const chunk of source) yield* codec.write(chunk)
    const tail = codec.finish()
    if (tail.length) yield tail
  } finally {
    codec.close()
  }
}

module.exports = { SilkEncoder, SilkDecoder, transform }
