import { Buffer } from 'node:buffer'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { performance } from 'node:perf_hooks'

import { decode, encode, getDuration, type EncodeOptions } from 'silkr'

const sampleRate = 24000
const seconds = 5 * 60
const inputBytes = sampleRate * seconds * 2
const targetRates = [24000, 48000, 64000] as const

function makeSignal(): Buffer {
    const pcm = Buffer.allocUnsafe(inputBytes)
    let phase = 0
    let noiseState = 0x7a862cd1
    for (let sample = 0; sample < inputBytes / 2; sample++) {
        const time = sample / sampleRate
        phase += (170 + 65 * Math.sin(2 * Math.PI * 0.37 * time)) * 2 * Math.PI / sampleRate
        const envelope = Math.max(0, Math.sin(2 * Math.PI * 2.8 * time))
        noiseState = (Math.imul(1664525, noiseState) + 1013904223) >>> 0
        const noise = ((noiseState >>> 16) - 32768) / 32768
        const sound = 0.45 * Math.sin(phase) + 0.15 * Math.sin(3 * phase)
            + 0.12 * Math.sin(7 * phase) + 0.10 * noise
        pcm.writeInt16LE(Math.round(24000 * envelope * sound), sample * 2)
    }
    return pcm
}

async function main(): Promise<void> {
    const [input, output = 'artifacts/qq'] = process.argv.slice(2)
    const pcm = input === undefined ? makeSignal() : await readFile(input)
    if (pcm.length !== inputBytes) {
        throw new Error(`Expected ${inputBytes} bytes of 24 kHz signed 16-bit little-endian mono PCM`)
    }
    const directory = resolve(output)
    await mkdir(directory, { recursive: true })
    for (const bitRate of targetRates) {
        const options: EncodeOptions = { sampleRate, bitRate, useDtx: false, complexity: 2, tencentHeader: true }
        const encodeStart = performance.now()
        const silk = await encode(pcm, options)
        const encodeMs = performance.now() - encodeStart
        const decodeStart = performance.now()
        const decoded = await decode(silk, { sampleRate })
        const decodeMs = performance.now() - decodeStart
        const durationMs = getDuration(silk)
        if (durationMs !== seconds * 1000) {
            throw new Error(`Unexpected SILK duration of ${durationMs} ms`)
        }
        if (decoded.length !== inputBytes) {
            throw new Error(`Unexpected decoded PCM length of ${decoded.length} bytes`)
        }
        const path = join(directory, `qq-${bitRate / 1000}kbps.silk`)
        await writeFile(path, silk)
        const encodeSpeed = (durationMs / encodeMs).toFixed(1)
        const decodeSpeed = (durationMs / decodeMs).toFixed(1)
        const actualKbps = (silk.byteLength * 8 / durationMs).toFixed(1)
        console.log(`${bitRate / 1000} kbps target | ${actualKbps} kbps file | encode ${encodeMs.toFixed(1)} ms (${encodeSpeed}x) | decode ${decodeMs.toFixed(1)} ms (${decodeSpeed}x) | ${silk.byteLength} bytes | ${path}`)
    }
}

main().catch((error: unknown) => {
    console.error(error)
    process.exitCode = 1
})
