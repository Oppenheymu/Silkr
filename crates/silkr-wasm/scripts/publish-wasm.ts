import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { readFileSync, readdirSync } from 'node:fs'
import { join, resolve } from 'node:path'

interface RepositoryField {
    readonly type: string
    readonly url: string
    readonly directory: string
}

interface TarballManifest {
    readonly name: string
    readonly version: string
    readonly repository: RepositoryField
}

interface RegistryVersionMetadata {
    readonly dist: {
        readonly integrity: string
    }
}

const registry = 'https://registry.npmjs.org/'
const tarballDir = resolve(process.argv[2] ?? 'target/wasm-release')
const tarballs = readdirSync(tarballDir).filter((file) => file.endsWith('.tgz'))
assert.equal(tarballs.length, 1, `Expected exactly one tarball in ${tarballDir}`)
const firstTarball = tarballs[0]
assert.ok(firstTarball)
const path = join(tarballDir, firstTarball)
const data = readFileSync(path)
const integrity = 'sha512-' + createHash('sha512').update(data).digest('base64')
const manifest = JSON.parse(execFileSync('tar', ['-xzOf', '-', 'package/package.json'], {
    input: data,
    encoding: 'utf8',
})) as TarballManifest

assert.equal(manifest.name, '@silkr/wasm')
assert.equal(manifest.repository.url, 'https://github.com/Oppenheymu/Silkr.git')
assert.equal(manifest.repository.directory, 'crates/silkr-wasm')
assert.equal(manifest.version, process.env.RELEASE_VERSION, 'The requested release version does not match the tarball')

const spec = `${manifest.name}@${manifest.version}`
const response = await fetch(new URL(`${encodeURIComponent(manifest.name)}/${manifest.version}`, registry), {
    headers: { 'cache-control': 'no-cache' },
    signal: AbortSignal.timeout(30_000),
})
if (response.status === 404) {
    await response.body?.cancel()
    execFileSync('npm', ['publish', path, '--registry', registry, '--access', 'public', '--ignore-scripts'], {
        stdio: 'inherit',
    })
} else {
    assert.ok(response.ok, `Registry lookup for ${spec} failed with HTTP ${response.status}`)
    const metadata = await response.json() as RegistryVersionMetadata
    assert.equal(metadata.dist.integrity, integrity, `${spec} already exists with different contents`)
    console.log(`${spec} already matches the verified tarball`)
}
