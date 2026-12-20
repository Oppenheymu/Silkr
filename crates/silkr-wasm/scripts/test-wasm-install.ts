import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { mkdtempSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'

const tarballDir = resolve(process.argv[2] ?? 'target/wasm-release')
const tarballs = readdirSync(tarballDir).filter((file) => file.endsWith('.tgz'))
assert.equal(tarballs.length, 1, `Expected exactly one tarball in ${tarballDir}`)
const firstTarball = tarballs[0]
assert.ok(firstTarball)
const tarballPath = join(tarballDir, firstTarball)

const rawNpmExecPath = process.env.npm_execpath
if (!rawNpmExecPath) {
    throw new Error('Expected npm_execpath to be set by npm')
}

const workDir = mkdtempSync(join(tmpdir(), 'silkr-wasm-smoke-'))
try {
    writeFileSync(join(workDir, 'package.json'), JSON.stringify({ name: 'smoke', private: true, type: 'module' }))
    execFileSync(process.execPath, [rawNpmExecPath, 'install', '--no-save', tarballPath], {
        cwd: workDir,
        stdio: 'inherit',
    })
    const script = `
        import assert from 'node:assert/strict'
        import { readFile } from 'node:fs/promises'
        import { createRequire } from 'node:module'
        import { createSilkr } from '@silkr/wasm'

        const require = createRequire(import.meta.url)
        const wasmPath = require.resolve('@silkr/wasm/silkr_wasm.wasm')
        const codec = await createSilkr(await readFile(wasmPath))
        const pcm = new Uint8Array(960)
        const silk = codec.encode(pcm, { sampleRate: 24000, tencentHeader: true })
        assert.equal(codec.getDuration(silk), 20)
        const decoded = codec.decode(silk, { sampleRate: 24000 })
        assert.equal(decoded.length, 960)
        console.log('Smoke test passed for @silkr/wasm')
    `
    execFileSync(process.execPath, ['--input-type=module', '-e', script], {
        cwd: workDir,
        stdio: 'inherit',
    })
} finally {
    rmSync(workDir, { recursive: true, force: true })
}
