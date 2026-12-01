import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { setTimeout } from 'node:timers/promises'
import { readTarballs, registry } from './npm-tarballs.mjs'

const { main, platforms } = readTarballs(process.argv[2])
const version = main.manifest.version
assert.equal(version, process.env.RELEASE_VERSION, 'The requested release version does not match the tarballs')
const packages = [...platforms, main]

async function published(entry) {
  const name = entry.manifest.name
  const response = await fetch(new URL(`${encodeURIComponent(name)}/${version}`, registry), {
    headers: { 'cache-control': 'no-cache' },
    signal: AbortSignal.timeout(30_000),
  })
  if (response.status === 404) {
    await response.body?.cancel()
    return false
  }
  assert.ok(response.ok, `Registry lookup for ${name}@${version} failed with HTTP ${response.status}`)
  const { dist } = await response.json()
  assert.equal(dist.integrity, entry.integrity, `${name}@${version} already exists with different contents`)
  return true
}

// Check all versions before any write so that a conflict cannot cause a partial release.
const existing = await Promise.all(packages.map(published))
for (const [index, entry] of packages.entries()) {
  const spec = `${entry.manifest.name}@${version}`
  if (existing[index]) {
    console.log(`${spec} already matches the verified tarball`)
    continue
  }

  execFileSync('npm', ['publish', entry.path, '--registry', registry, '--access', 'public', '--ignore-scripts'], {
    stdio: 'inherit',
  })
  // Wait for registry visibility before moving on to the next package.
  for (let attempt = 0; !(await published(entry)); attempt++) {
    assert.ok(attempt < 60, `Timed out waiting for ${spec} to become visible`)
    await setTimeout(10_000)
  }
}
