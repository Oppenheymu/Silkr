import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { readFileSync, readdirSync } from 'node:fs'
import { resolve } from 'node:path'

const rules = {
  'darwin-arm64': { os: ['darwin'], cpu: ['arm64'] },
  'darwin-x64': { os: ['darwin'], cpu: ['x64'] },
  'linux-x64-gnu': { os: ['linux'], cpu: ['x64'], libc: ['glibc'] },
  'linux-x64-musl': { os: ['linux'], cpu: ['x64'], libc: ['musl'] },
  'win32-x64-msvc': { os: ['win32'], cpu: ['x64'] },
}

export const registry = 'https://registry.npmjs.org/'

export function readTarballs(directory) {
  const packages = new Map()
  for (const filename of readdirSync(directory).filter((file) => file.endsWith('.tgz'))) {
    const path = resolve(directory, filename)
    const data = readFileSync(path)
    const integrity = 'sha512-' + createHash('sha512').update(data).digest('base64')
    const manifest = JSON.parse(execFileSync('tar', [
      '-xzOf', '-', 'package/package.json',
    ], { input: data, encoding: 'utf8' }))
    assert.equal(manifest.repository.url, 'https://github.com/Oppenheymu/Silkr.git')
    assert.deepEqual(manifest.publishConfig, { access: 'public', registry })
    assert.ok(!packages.has(manifest.name), `Duplicate tarball for ${manifest.name}`)
    packages.set(manifest.name, { filename, path, data, integrity, manifest })
  }

  const main = packages.get('silkr')
  assert.ok(main, 'Missing the silkr tarball')
  const { version, optionalDependencies } = main.manifest
  assert.equal(packages.size, 1 + Object.keys(rules).length)
  const expected = {}
  for (const [platform, rule] of Object.entries(rules)) {
    const name = `@silkr/silkr-${platform}`
    const entry = packages.get(name)
    assert.ok(entry, `Missing the ${name} tarball`)
    const { os, cpu, libc, main: binary } = entry.manifest
    assert.deepEqual({ os, cpu, libc }, { libc: undefined, ...rule }, name)
    assert.equal(binary, `silkr.${platform}.node`)
    assert.equal(entry.manifest.version, version, name)
    expected[name] = version
  }
  assert.deepEqual(optionalDependencies, expected)
  return { main, platforms: Object.keys(expected).map((name) => packages.get(name)) }
}
