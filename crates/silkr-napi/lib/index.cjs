'use strict'

const { addAbortListener } = require('node:events')
const native = require('./native.cjs')
const { aborted, failure, isSilkrError, normalize, viewArguments } = require('./validation.cjs')

async function run(input, options, encoding) {
  const { values, signal } = normalize(options, encoding, true)
  const operation = encoding ? native.encode : native.decode
  if (signal === undefined) return operation(values, ...viewArguments(input))

  const token = new native.Cancellation()
  return cancellable(operation(values, ...viewArguments(input), token), token, signal)
}

// Keep the queued work independent of the caller's input view. Abort may
// settle the public promise before libuv dispatches the cancelled work item.
function cancellable(work, token, signal) {
  return new Promise((resolve, reject) => {
    let settled = false
    let listener
    function dispose() {
      try {
        if (listener) listener[Symbol.dispose]()
      } catch {
        // An overridden removeEventListener may fail after registration.
      }
      EventTarget.prototype.removeEventListener.call(signal, 'abort', cancel)
    }
    function settle(callback, result) {
      if (settled) return
      settled = true
      dispose()
      callback(result)
    }
    function cancel() {
      token.cancel()
      settle(reject, failure('ABORTED', 'The operation was aborted'))
    }
    // Always observe worker rejection, even if listener registration fails.
    work.then(value => settle(resolve, value), error => settle(reject, error))
    try {
      listener = addAbortListener(signal, cancel)
      if (settled) dispose()
      else if (aborted(signal)) cancel()
    } catch {
      token.cancel()
      if (settled) dispose()
      settle(reject, failure('INVALID_OPTION', 'Invalid AbortSignal listener'))
    }
  })
}

exports.encode = function encode(pcm, options) {
  return run(pcm, options, true)
}

exports.encodeSync = function encodeSync(pcm, options) {
  return native.encodeSync(normalize(options, true).values, ...viewArguments(pcm))
}

exports.decode = function decode(silk, options) {
  return run(silk, options, false)
}

exports.decodeSync = function decodeSync(silk, options) {
  return native.decodeSync(normalize(options, false).values, ...viewArguments(silk))
}

exports.getDuration = function getDuration(silk) {
  return native.getDuration(...viewArguments(silk))
}

exports.isSilkrError = isSilkrError

exports.inspect = function inspect(silk) {
  return native.inspect(...viewArguments(silk))
}

const wav = require('./wav.cjs')
exports.wavToPcm = wav.wavToPcm
exports.pcmToWav = wav.pcmToWav

const streams = require('./streams.cjs')
exports.SilkEncoder = streams.SilkEncoder
exports.SilkDecoder = streams.SilkDecoder
exports.encodeStream = function encodeStream(source, options) {
  return streams.transform(new streams.SilkEncoder(options), source)
}
exports.decodeStream = function decodeStream(source, options) {
  return streams.transform(new streams.SilkDecoder(options), source)
}
