import assert from 'node:assert/strict'
import { Buffer } from 'node:buffer'
import { createHash } from 'node:crypto'
import { cpus, release } from 'node:os'
import { performance } from 'node:perf_hooks'
import { pathToFileURL } from 'node:url'

type Codec = Pick<typeof import('silkr'), 'encode' | 'decode' | 'encodeSync' | 'decodeSync' | 'getDuration'>
type Sample = number | Buffer
type Run = () => Sample | Promise<Buffer>

const entry = process.argv[2]
const codec: Codec = await import(entry ? pathToFileURL(entry).href : 'silkr')
const sampleRate = 24000
const options = { sampleRate, bitRate: 24000, useDtx: false, complexity: 2, tencentHeader: true } as const
const rounds = 7

function signal(frames: number): Buffer {
    const pcm = Buffer.alloc(frames * sampleRate / 50 * 2)
    let state = 0x7a862cd1
    for (let i = 0; i < pcm.length / 2; i++) {
        state = (Math.imul(1664525, state) + 1013904223) >>> 0
        const phase = 2 * Math.PI * i / sampleRate
        const noise = ((state >>> 16) - 32768) / 16
        const tone = 14000 * Math.sin(223 * phase) + 4500 * Math.sin(669 * phase)
        pcm.writeInt16LE(Math.round(tone * (0.6 + 0.4 * Math.sin(3 * phase)) + noise), i * 2)
    }
    return pcm
}

function hash(bytes: Buffer): string {
    return createHash('sha256').update(bytes).digest('hex')
}

async function measure(run: Run, expected: Sample, batch: number): Promise<number[]> {
    const samples: number[] = []
    for (let round = 0; round <= rounds; round++) {
        let output: Sample | undefined
        const start = performance.now()
        for (let call = 0; call < batch; call++) {
            const value = run()
            output = value instanceof Promise ? await value : value
        }
        const elapsed = performance.now() - start
        assert.deepEqual(output, expected)
        if (round > 0) samples.push(elapsed * 1000 / batch)
    }
    return samples
}

async function benchmark(frames: number): Promise<void> {
    const pcm = signal(frames)
    const silk = codec.encodeSync(pcm, options)
    const decoded = codec.decodeSync(silk, { sampleRate })
    const duration = frames * 20
    assert.equal(decoded.length, pcm.length)
    assert.equal(codec.getDuration(silk), duration)
    console.log(JSON.stringify({
        duration, pcmBytes: pcm.length, silkBytes: silk.length,
        pcmSha256: hash(pcm), silkSha256: hash(silk), decodedSha256: hash(decoded),
    }))
    const batch = frames === 1 ? 128 : 1
    const cases: Array<[string, Run, Sample, number]> = [
        ['encodeSync', () => codec.encodeSync(pcm, options), silk, batch],
        ['encode', () => codec.encode(pcm, options), silk, batch],
        ['decodeSync', () => codec.decodeSync(silk, { sampleRate }), decoded, batch],
        ['decode', () => codec.decode(silk, { sampleRate }), decoded, batch],
        ['getDuration', () => codec.getDuration(silk), duration, batch * 8],
        ['copyPCM', () => Buffer.from(pcm), pcm, batch * 8],
        ['copySILK', () => Buffer.from(silk), silk, batch * 8],
    ]
    for (const [name, run, expected, calls] of cases) {
        const samples = await measure(run, expected, calls)
        const median = [...samples].sort((a, b) => a - b)[Math.floor(rounds / 2)]
        assert.ok(median !== undefined)
        console.log(JSON.stringify({
            duration, name, calls, medianUs: Number(median.toFixed(3)),
            samplesUs: samples.map(time => Number(time.toFixed(3))),
        }))
    }
}

console.log(JSON.stringify({
    entry: entry ?? 'silkr', platform: process.platform, release: release(), arch: process.arch,
    node: process.version, cpu: cpus()[0]?.model, workers: process.env.UV_THREADPOOL_SIZE ?? 'default',
    options, rounds,
}))
await benchmark(1)
await benchmark(500)
