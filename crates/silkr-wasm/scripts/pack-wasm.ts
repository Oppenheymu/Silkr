import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

interface RepositoryField {
    readonly type: string
    readonly url: string
    readonly directory: string
}

interface PublishConfig {
    readonly access: string
    readonly registry: string
}

interface WasmManifest {
    readonly name: string
    readonly version: string
    readonly description: string
    readonly license: string
    readonly type: string
    readonly repository: RepositoryField
    readonly publishConfig: PublishConfig
    readonly main: string
    readonly types: string
    readonly exports: Readonly<Record<string, string | Readonly<Record<string, string>>>>
    readonly files: readonly string[]
    readonly scripts?: Readonly<Record<string, string>>
}

interface CargoPackage {
    readonly name: string
    readonly version: string
}

interface CargoMetadata {
    readonly packages: readonly CargoPackage[]
}

interface NpmPackFile {
    readonly path: string
}

interface NpmPackResult {
    readonly filename: string
    readonly files: readonly NpmPackFile[]
}

const packageRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const repoRoot = resolve(packageRoot, '../..')
const manifest = JSON.parse(readFileSync(join(packageRoot, 'package.json'), 'utf8')) as WasmManifest

assert.equal(manifest.name, '@silkr/wasm')
assert.equal(manifest.repository.url, 'https://github.com/Oppenheymu/Silkr.git')
assert.equal(manifest.repository.directory, 'crates/silkr-wasm')
assert.deepEqual(manifest.publishConfig, {
    access: 'public',
    registry: 'https://registry.npmjs.org/',
})

const cargo = JSON.parse(execFileSync('cargo', [
    'metadata', '--locked', '--no-deps', '--format-version', '1',
    '--manifest-path', join(repoRoot, 'Cargo.toml'),
], { encoding: 'utf8' })) as CargoMetadata
const workspaceVersion = cargo.packages.find(({ name }) => name === 'silkr-core')?.version
assert.equal(manifest.version, workspaceVersion, 'Version mismatch between @silkr/wasm and silkr-core')

const rawNpmExecPath = process.env.npm_execpath
if (!rawNpmExecPath) {
    throw new Error('Expected npm_execpath to be set by npm')
}

const wasmBinary = join(packageRoot, 'target/wasm32-unknown-unknown/release/silkr_wasm.wasm')
const stagingDir = join(packageRoot, 'target/wasm-package')
const destination = resolve(packageRoot, process.argv[2] ?? 'target/wasm-release')

rmSync(stagingDir, { recursive: true, force: true })
mkdirSync(join(stagingDir, 'lib'), { recursive: true })
mkdirSync(destination, { recursive: true })

copyFileSync(join(packageRoot, 'lib/index.mjs'), join(stagingDir, 'lib/index.mjs'))
copyFileSync(join(packageRoot, 'lib/index.d.ts'), join(stagingDir, 'lib/index.d.ts'))
copyFileSync(join(packageRoot, 'README.md'), join(stagingDir, 'README.md'))
copyFileSync(wasmBinary, join(stagingDir, 'silkr_wasm.wasm'))
copyFileSync(join(repoRoot, 'LICENSE'), join(stagingDir, 'LICENSE'))
copyFileSync(join(repoRoot, 'NOTICE'), join(stagingDir, 'NOTICE'))

const { scripts: _scripts, ...runtimeManifest } = manifest
writeFileSync(join(stagingDir, 'package.json'), JSON.stringify(runtimeManifest, null, 2) + '\n')

const expectedFiles: readonly string[] = [
    'LICENSE', 'NOTICE', 'README.md', 'lib/index.d.ts', 'lib/index.mjs', 'package.json', 'silkr_wasm.wasm',
]
const results = JSON.parse(execFileSync(process.execPath, [
    rawNpmExecPath, 'pack', '--ignore-scripts', '--json',
    '--pack-destination', destination, stagingDir,
], { encoding: 'utf8' })) as readonly NpmPackResult[]
const packed = results[0]
assert.ok(packed, 'npm pack returned no output')
assert.deepEqual(packed.files.map(({ path }) => path).sort(), expectedFiles)
console.log(packed.filename)
