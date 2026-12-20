import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { localPlatform, readLocalTarballs, readTarballs, registry } from './npm-tarballs.ts'

interface RepositoryField {
    readonly type: string
    readonly url: string
    readonly directory?: string
}

interface NapiConfig {
    readonly binaryName: string
    readonly packageName: string
    readonly targets: readonly string[]
    readonly dtsHeaderFile: string
}

interface RootManifest {
    readonly name: string
    readonly version: string
    readonly description: string
    readonly license: string
    readonly type?: string
    readonly repository: RepositoryField
    readonly main: string
    readonly types: string
    readonly files: readonly string[]
    readonly engines: Readonly<Record<string, string>>
    readonly exports: Readonly<Record<string, Readonly<Record<string, string>>>>
    readonly napi: NapiConfig
    readonly scripts: Readonly<Record<string, string>>
    readonly devDependencies: Readonly<Record<string, string>>
}

interface PackageLock {
    readonly version: string
    readonly packages: Readonly<Record<string, { readonly version?: string }>>
}

interface CargoPackage {
    readonly name: string
    readonly version: string
    readonly repository: string | null
}

interface CargoMetadata {
    readonly packages: readonly CargoPackage[]
}

interface PlatformManifest {
    readonly name: string
    readonly version: string
    readonly repository: RepositoryField
    readonly main: string
    readonly files: string[]
    publishConfig?: { readonly access: string; readonly registry: string }
}

interface NpmPackFile {
    readonly path: string
}

interface NpmPackResult {
    readonly filename: string
    readonly files: readonly NpmPackFile[]
}

function readJson<T>(path: string): T {
    return JSON.parse(readFileSync(path, 'utf8')) as T
}

function writeJson(path: string, data: object): void {
    writeFileSync(path, JSON.stringify(data, null, 2) + '\n')
}

const rawNpmExecPath = process.env.npm_execpath
if (!rawNpmExecPath) {
    throw new Error('Expected npm_execpath to be set by npm')
}
const npmExecPath: string = rawNpmExecPath

const repoRoot = resolve('../..')
const manifest = readJson<RootManifest>('package.json')
const lock = readJson<PackageLock>('package-lock.json')
const { name, version, repository, napi } = manifest

assert.equal(name, 'silkr')
assert.equal(napi.binaryName, 'silkr')
assert.equal(napi.packageName, '@silkr/silkr')
assert.equal(repository.url, 'https://github.com/Oppenheymu/Silkr.git')
assert.equal(repository.directory, 'crates/silkr-napi')
assert.equal(lock.version, version)
assert.equal(lock.packages['']?.version, version)

const cargo = JSON.parse(execFileSync('cargo', [
    'metadata', '--locked', '--no-deps', '--format-version', '1',
], { encoding: 'utf8' })) as CargoMetadata
for (const crate of cargo.packages) {
    assert.equal(crate.version, version, `Version mismatch in ${crate.name}`)
    assert.equal(crate.repository, repository.url, `Repository mismatch in ${crate.name}`)
}

const local = process.argv[2] === '--local' ? process.argv[3] ?? localPlatform() : undefined
const platformRoot = local ? 'artifacts/npm-local/platforms' : 'artifacts/npm-platforms'
const generated = readdirSync(platformRoot).sort()
assert.equal(generated.length, napi.targets.length)
if (local !== undefined) assert.ok(generated.includes(local), `Unrecognized local target: ${local}`)
const platforms = local ? [local] : generated
const destination = resolve(local ? join('artifacts/npm-local/tarballs', local) : 'artifacts/npm-release')
mkdirSync(destination, { recursive: true })

function pack(directory: string, expectedFiles: readonly string[]): void {
    const results = JSON.parse(execFileSync(process.execPath, [
        npmExecPath, 'pack', '--ignore-scripts', '--json',
        '--pack-destination', destination, resolve(directory),
    ], { encoding: 'utf8' })) as readonly NpmPackResult[]
    const packed = results[0]
    assert.ok(packed, `npm pack returned no output for ${directory}`)
    assert.deepEqual(packed.files.map(({ path }) => path).sort(), [...expectedFiles].sort())
    console.log(packed.filename)
}

const optionalDependencies: Record<string, string> = {}
const publishConfig = { access: 'public', registry } as const
const packageDocs = ['LICENSE', 'NOTICE', 'README.md'] as const
const rootDocSet = new Set<string>(packageDocs)

for (const platform of platforms) {
    const directory = join(platformRoot, platform)
    const path = join(directory, 'package.json')
    const platformManifest = readJson<PlatformManifest>(path)
    const binary: string = `${napi.binaryName}.${platform}.node`
    assert.equal(platformManifest.name, `${napi.packageName}-${platform}`)
    assert.equal(platformManifest.version, version)
    assert.deepEqual(platformManifest.repository, repository)
    assert.equal(platformManifest.main, binary)
    assert.deepEqual(platformManifest.files, [binary])
    if (local) copyFileSync(join('lib', binary), join(directory, binary))

    for (const file of ['LICENSE', 'NOTICE'] as const) {
        copyFileSync(join(repoRoot, file), join(directory, file))
    }
    platformManifest.files.push('NOTICE')
    platformManifest.publishConfig = publishConfig
    writeJson(path, platformManifest)
    optionalDependencies[platformManifest.name] = version
    pack(directory, [binary, 'package.json', ...packageDocs])
}

const mainDirectory = local ? 'artifacts/npm-local/main' : 'artifacts/npm-main'
mkdirSync(mainDirectory, { recursive: true })
const files = [
    'lib/index.cjs', 'lib/streams.cjs', 'lib/validation.cjs', 'lib/wav.cjs',
    'lib/native.cjs', 'lib/native.d.cts', 'lib/index.d.ts', 'NOTICE',
]
assert.deepEqual([...manifest.files].sort(), [...files, 'lib/silkr.*.node'].sort())
for (const file of new Set<string>([...files, ...packageDocs])) {
    const source = file === 'lib/native.cjs' && !local
        ? join('artifacts/native', 'native.cjs')
        : rootDocSet.has(file)
            ? join(repoRoot, file)
            : file
    const destinationPath = join(mainDirectory, file)
    mkdirSync(dirname(destinationPath), { recursive: true })
    copyFileSync(source, destinationPath)
}
const { napi: _napi, scripts: _scripts, devDependencies: _devDependencies, ...runtime } = manifest
writeJson(join(mainDirectory, 'package.json'), { ...runtime, files, optionalDependencies, publishConfig })
pack(mainDirectory, ['package.json', ...new Set<string>([...files, ...packageDocs])])
if (local) readLocalTarballs(local)
else readTarballs(destination)
