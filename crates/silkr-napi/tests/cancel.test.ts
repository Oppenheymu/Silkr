import assert from 'node:assert/strict'
import { Buffer } from 'node:buffer'
import { execFileSync } from 'node:child_process'
import { getEventListeners } from 'node:events'
import { test } from 'node:test'
import { setTimeout } from 'node:timers/promises'

import { decode, decodeSync, encode, encodeSync } from 'silkr'

const pcm = Buffer.alloc(960 * 3)
const silk = encodeSync(pcm)
const aborted = { code: 'ABORTED' }

test('a queued abort rejects before a single busy worker becomes available', () => {
    // Pool size must be set before Node starts. Use real codec work as the blocker.
    execFileSync(process.execPath, ['--input-type=module', '-e', `
        import assert from 'node:assert/strict'
        import { encode } from 'silkr'
        const first = new AbortController()
        const second = new AbortController()
        const busy = encode(Buffer.alloc(960 * 5000, 42), { signal: first.signal })
            .then(() => 'finished', error => error.code)
        const queued = encode(Buffer.alloc(960), { signal: second.signal })
            .then(() => 'unexpected', error => error.code)
        second.abort()
        assert.equal(await Promise.race([busy, queued]), 'ABORTED')
        first.abort()
        assert.equal(await busy, 'ABORTED')
    `], { env: { ...process.env, UV_THREADPOOL_SIZE: '1' } })
})

test('an already aborted signal rejects both operations without adding listeners', async () => {
    const signal = AbortSignal.abort(new Error('caller supplied reason'))
    await assert.rejects(encode(pcm, { signal }), aborted)
    await assert.rejects(decode(silk, { signal }), aborted)
    assert.deepEqual(getEventListeners(signal, 'abort'), [])
})

test('failed signal registration also handles native rejection', async () => {
    const { signal } = new AbortController()
    Object.defineProperty(signal, 'addEventListener', { value: null })
    await assert.rejects(decode(Buffer.alloc(30), { signal }), { code: 'INVALID_OPTION' })
    const partial = new AbortController().signal
    Object.defineProperty(partial, 'addEventListener', {
        value(...args: Parameters<EventTarget['addEventListener']>) {
            EventTarget.prototype.addEventListener.call(partial, ...args)
            throw new Error('Registration failed')
        },
    })
    await assert.rejects(encode(pcm, { signal: partial }), { code: 'INVALID_OPTION' })
    assert.deepEqual(getEventListeners(partial, 'abort'), [])
    const other = new AbortController()
    Object.defineProperty(other.signal, 'removeEventListener', { value: null })
    assert.deepEqual(await encode(pcm, { signal: other.signal }), silk)
    assert.deepEqual(getEventListeners(other.signal, 'abort'), [])
})

test('abort during registration and ineffective listener removal leave no listeners', async () => {
    const controller = new AbortController()
    const { signal } = controller
    Object.defineProperty(signal, 'addEventListener', {
        value(...args: Parameters<EventTarget['addEventListener']>) {
            controller.abort()
            EventTarget.prototype.addEventListener.call(signal, ...args)
        },
    })
    await assert.rejects(encode(pcm, { signal }), aborted)
    assert.deepEqual(getEventListeners(signal, 'abort'), [])

    const other = new AbortController().signal
    Object.defineProperty(other, 'removeEventListener', { value: () => undefined })
    assert.deepEqual(await decode(silk, { signal: other }), decodeSync(silk))
    assert.deepEqual(getEventListeners(other, 'abort'), [])
})

test('immediate repeated abort cancels a batch without affecting other calls', async () => {
    const controller = new AbortController()
    const { signal } = controller
    const stop = (event: Event) => event.stopImmediatePropagation()
    signal.addEventListener('abort', stop)
    const pending = Array.from({ length: 8 }, (_, index) =>
        index % 2 === 0 ? encode(pcm, { signal }) : decode(silk, { signal }))
    const other = new AbortController()
    const unaffected = Promise.all([
        encode(pcm, { signal: other.signal }),
        decode(silk, { signal: other.signal }),
    ])
    controller.abort()
    controller.abort()
    await Promise.all(pending.map(operation => assert.rejects(operation, aborted)))
    assert.deepEqual(await unaffected, [silk, decodeSync(silk)])
    assert.deepEqual(getEventListeners(signal, 'abort'), [stop])
    assert.deepEqual(getEventListeners(other.signal, 'abort'), [])
})

test('abort after yielding the event loop interrupts long encoding and PLC decoding', async () => {
    const controller = new AbortController()
    const { signal } = controller
    const longPcm = Buffer.alloc(960 * 10000, 0x42)
    const lostPackets = Buffer.concat([silk, Buffer.alloc(2 * 20000)])
    const pending = Promise.all([
        assert.rejects(encode(longPcm, { signal }), aborted),
        assert.rejects(decode(lostPackets, { signal }), aborted),
    ])
    await setTimeout(5)
    controller.abort()
    await pending
    assert.deepEqual(getEventListeners(signal, 'abort'), [])
})

test('success and failures remove listeners before a later abort', async () => {
    const controller = new AbortController()
    const { signal } = controller
    const encoded = encode(pcm, { signal })
    const decoded = decode(await encoded, { signal })
    await decoded
    assert.deepEqual(getEventListeners(signal, 'abort'), [])
    await assert.rejects(decode(Buffer.from('invalid'), { signal }), { code: 'INVALID_HEADER' })
    await assert.rejects(encode(pcm, { signal, maxInputBytes: 0 }), { code: 'LIMIT_EXCEEDED' })
    assert.deepEqual(getEventListeners(signal, 'abort'), [])
    controller.abort()
    assert.deepEqual(await encoded, silk)
    assert.deepEqual(await decoded, decodeSync(silk))
})
