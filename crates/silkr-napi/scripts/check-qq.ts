import assert from 'node:assert/strict'
import { readdir, readFile, stat } from 'node:fs/promises'
import { join } from 'node:path'
import { decode, getDuration, inspect } from 'silkr'

const directory = process.argv[2] ?? process.env.SILKR_QQ_DIR
if (!directory) throw new Error('Pass a directory of authorized Tencent SILK samples')
const rates = [8000, 12000, 16000, 24000, 32000, 44100, 48000] as const
const limits = { maxInputBytes: 32 * 1024 * 1024, maxDurationMs: 600000, maxOutputBytes: 57600000 }
const files = (await readdir(directory, { withFileTypes: true }))
    .filter(entry => entry.isFile() && /\.(silk|slk|amr)$/i.test(entry.name))
    .map(entry => entry.name).sort()
assert.ok(files.length, 'No .silk, .slk or .amr files found')
for (const [index, name] of files.entries()) {
    const path = join(directory, name)
    const label = 'Sample ' + (index + 1)
    assert.ok((await stat(path)).size <= limits.maxInputBytes, label + ' exceeds the input limit')
    const data = await readFile(path)
    const info = inspect(data)
    assert.equal(info.container, 'tencent', label)
    assert.equal(getDuration(data), info.durationMs, label)
    assert.equal(info.frameCount * 20, info.durationMs, label)
    assert.ok(info.packetCount > info.emptyPacketCount, label + ' contains no received audio')
    for (const sampleRate of rates) {
        const pcm = await decode(data, { ...limits, sampleRate })
        assert.equal(pcm.length, sampleRate / 50 * 2 * info.frameCount, label)
    }
    console.log(label, info)
}
console.log('Checked %d external files at %d output rates', files.length, rates.length)
