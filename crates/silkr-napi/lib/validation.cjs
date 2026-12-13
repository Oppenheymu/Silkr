'use strict'

const { types } = require('node:util')
const typedArray = Object.getPrototypeOf(Uint8Array.prototype)
const getter = (target, name) => Object.getOwnPropertyDescriptor(target, name).get
const getBuffer = getter(typedArray, 'buffer')
const getOffset = getter(typedArray, 'byteOffset')
const getLength = getter(typedArray, 'byteLength')
const getAborted = getter(AbortSignal.prototype, 'aborted')
const apply = Reflect.apply

const codes = new Set([
  'INVALID_INPUT', 'INVALID_OPTION', 'EMPTY_PCM', 'INCOMPLETE_SAMPLE', 'PCM_TOO_SHORT',
  'INVALID_HEADER', 'EMPTY_STREAM', 'MISSING_TRAILER', 'TRAILING_DATA', 'TRUNCATED_LENGTH',
  'PACKET_TOO_LARGE', 'TRUNCATED_PACKET', 'CORRUPT_PACKET', 'MISSING_PACKET',
  'DURATION_OVERFLOW', 'CODEC_ERROR', 'LIMIT_EXCEEDED', 'ALLOCATION_FAILED', 'ABORTED',
  'INVALID_WAV', 'UNSUPPORTED_WAV', 'INVALID_STATE',
])

function isSilkrError(error) {
  return types.isNativeError(error) && codes.has(error.code)
}

function failure(code, message) {
  const Kind = code === 'INVALID_INPUT' || code === 'INVALID_OPTION' ? TypeError : Error
  return Object.assign(new Kind(message), { code })
}

function viewArguments(input) {
  if (!types.isUint8Array(input)) {
    throw failure('INVALID_INPUT', 'Expected a Buffer or Uint8Array')
  }
  const buffer = apply(getBuffer, input, [])
  if (!types.isArrayBuffer(buffer)) {
    throw failure('INVALID_INPUT', 'Shared input buffers are not supported')
  }
  const length = apply(getLength, input, [])
  if (length === 0) {
    // Detached and out-of-bounds views report zero length too.
    try {
      apply(typedArray.values, input, [])
    } catch {
      throw failure('INVALID_INPUT', 'Invalid byte view')
    }
  }
  return [apply(getOffset, input, []), length, buffer]
}

function bytes(input) {
  const [offset, length, buffer] = viewArguments(input)
  // Buffer.from(ArrayBuffer) reads a potentially shadowed byteLength.
  const view = new Uint8Array(buffer, offset, length)
  return apply(Buffer.prototype.subarray, view, [])
}

const limits = ['sampleRate', 'maxInputBytes', 'maxOutputBytes', 'maxDurationMs']
const encodeFields = [...limits, 'bitRate', 'maxInternalSampleRate', 'complexity',
  'packetLossPercentage', 'useDtx', 'useInBandFec', 'tencentHeader']
const decodeFields = [...limits, 'lossConcealment']
const flags = new Set(['useDtx', 'useInBandFec', 'tencentHeader', 'lossConcealment'])

function aborted(signal) {
  try {
    return apply(getAborted, signal, [])
  } catch {
    throw failure('INVALID_OPTION', 'Expected an AbortSignal')
  }
}

function normalize(options = {}, encoding, async = false) {
  if (options === null || typeof options !== 'object' || Array.isArray(options)
    || ArrayBuffer.isView(options) || types.isAnyArrayBuffer(options) || types.isBoxedPrimitive(options)) {
    throw failure('INVALID_OPTION', 'Expected an options object')
  }
  // Read known properties once, before borrowing or snapshotting an input view.
  const values = Object.create(null)
  for (const key of encoding ? encodeFields : decodeFields) {
    const value = options[key]
    if (value === undefined) continue
    if (flags.has(key) ? typeof value !== 'boolean' : !Number.isSafeInteger(value) || value < 0) {
      throw failure('INVALID_OPTION', 'Invalid ' + key)
    }
    values[key] = value
  }
  const signal = options.signal
  if (signal !== undefined) {
    if (!async) throw failure('INVALID_OPTION', 'signal requires an asynchronous operation')
    if (aborted(signal)) throw failure('ABORTED', 'The operation was aborted')
  }
  return { values, signal }
}

module.exports = { aborted, bytes, failure, isSilkrError, normalize, viewArguments }
