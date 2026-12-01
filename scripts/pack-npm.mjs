import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'

const readJson = (path) => JSON.parse(readFileSync(path, 'utf8'))
const writeJson = (path, data) => writeFileSync(path, JSON.stringify(data, null, 2) + '\n')
const manifest = readJson('package.json')
const lock = readJson('package-lock.json')
const { name, version, repository, napi } = manifest

assert.equal(name, 'silkr')
assert.equal(napi.binaryName, 'silkr')
assert.equal(napi.packageName, '@silkr/silkr')
assert.equal(repository.url, 'https://github.com/Oppenheymu/Silkr.git')
assert.equal(lock.version, version)
assert.equal(lock.packages[''].version, version)

const cargo = JSON.parse(execFileSync('cargo', [
  'metadata', '--locked', '--no-deps', '--format-version', '1',
], { encoding: 'utf8' }))
for (const crate of cargo.packages) {
  assert.equal(crate.version, version, `Version mismatch in ${crate.name}`)
  assert.equal(crate.repository, repository.url, `Repository mismatch in ${crate.name}`)
}

const platformRoot = 'artifacts/npm-platforms'
const platforms = readdirSync(platformRoot).sort()
assert.equal(platforms.length, napi.targets.length)
const destination = resolve('artifacts/npm-release')
mkdirSync(destination)

function pack(directory, expectedFiles) {
  const [packed] = JSON.parse(execFileSync(process.execPath, [
    process.env.npm_execpath, 'pack', '--ignore-scripts', '--json',
    '--pack-destination', destination, resolve(directory),
  ], { encoding: 'utf8' }))
  assert.deepEqual(packed.files.map(({ path }) => path).sort(), expectedFiles.sort())
  console.log(packed.filename)
}

const optionalDependencies = {}
const publishConfig = { access: 'public', registry: 'https://registry.npmjs.org/' }
const packageDocs = ['LICENSE', 'NOTICE', 'README.md']

for (const platform of platforms) {
  const directory = join(platformRoot, platform)
  const path = join(directory, 'package.json')
  const platformManifest = readJson(path)
  const binary = `${napi.binaryName}.${platform}.node`
  assert.equal(platformManifest.name, `${napi.packageName}-${platform}`)
  assert.equal(platformManifest.version, version)
  assert.deepEqual(platformManifest.repository, repository)
  assert.equal(platformManifest.main, binary)
  assert.deepEqual(platformManifest.files, [binary])

  for (const file of ['LICENSE', 'NOTICE']) {
    copyFileSync(file, join(directory, file))
  }
  platformManifest.files.push('NOTICE')
  platformManifest.publishConfig = publishConfig
  writeJson(path, platformManifest)
  optionalDependencies[platformManifest.name] = version
  pack(directory, [binary, 'package.json', ...packageDocs])
}

const mainDirectory = 'artifacts/npm-main'
mkdirSync(mainDirectory)
const files = ['index.cjs', 'native.cjs', 'native.d.cts', 'index.d.ts', 'NOTICE']
for (const file of new Set([...files, ...packageDocs])) {
  const source = file === 'native.cjs' ? join('artifacts/native', file) : file
  copyFileSync(source, join(mainDirectory, file))
}
const { napi: _napi, scripts: _scripts, devDependencies: _devDependencies, ...runtime } = manifest
writeJson(join(mainDirectory, 'package.json'), { ...runtime, files, optionalDependencies, publishConfig })
pack(mainDirectory, ['package.json', ...new Set([...files, ...packageDocs])])
