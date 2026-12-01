'use strict'

const { types } = require('node:util')
const native = require('./native.cjs')

const typedArrayPrototype = Object.getPrototypeOf(Uint8Array.prototype)
const getBuffer = Object.getOwnPropertyDescriptor(typedArrayPrototype, 'buffer').get
const getOffset = Object.getOwnPropertyDescriptor(typedArrayPrototype, 'byteOffset').get
const getLength = Object.getOwnPropertyDescriptor(typedArrayPrototype, 'byteLength').get
const apply = Reflect.apply

function viewArguments(input) {
  if (!types.isUint8Array(input)) {
    throw Object.assign(new TypeError('Expected a Buffer or Uint8Array'), { code: 'INVALID_INPUT' })
  }
  const buffer = apply(getBuffer, input, [])
  if (!types.isArrayBuffer(buffer)) {
    throw Object.assign(new TypeError('Shared input buffers are not supported'), { code: 'INVALID_INPUT' })
  }
  return [apply(getOffset, input, []), apply(getLength, input, []), buffer]
}

exports.encode = async function encode(pcm, options) {
  return native.encode(options, ...viewArguments(pcm))
}

exports.encodeSync = function encodeSync(pcm, options) {
  return native.encodeSync(options, ...viewArguments(pcm))
}

exports.decode = async function decode(silk, options) {
  return native.decode(options, ...viewArguments(silk))
}

exports.decodeSync = function decodeSync(silk, options) {
  return native.decodeSync(options, ...viewArguments(silk))
}

exports.getDuration = function getDuration(silk) {
  return native.getDuration(...viewArguments(silk))
}
