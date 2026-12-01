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
    return undefined
  }
  assert.ok(response.ok, `Registry lookup for ${name}@${version} failed with HTTP ${response.status}`)
  const { dist } = await response.json()
  assert.equal(dist.integrity, entry.integrity, `${name}@${version} already exists with different contents`)
  return dist.tarball
}

function publish(entry, existing) {
  const spec = `${entry.manifest.name}@${version}`
  if (existing) {
    console.log(`${spec} already matches the verified tarball`)
    return
  }
  execFileSync('npm', ['publish', entry.path, '--registry', registry, '--access', 'public', '--ignore-scripts'], {
    stdio: 'inherit',
  })
}

async function waitUntilInstallable(entry) {
  let tarball
  for (let attempt = 0; attempt < 90; attempt++) {
    tarball ??= await published(entry)
    if (tarball) {
      const response = await fetch(tarball, { method: 'HEAD', signal: AbortSignal.timeout(30_000) })
      if (response.ok) return
      assert.equal(response.status, 404, `Registry tarball check failed for ${entry.manifest.name}`)
    }
    await setTimeout(10_000)
  }
  throw new Error(`Timed out waiting for ${entry.manifest.name}@${version} to become installable`)
}

// Check all versions before any write so that a conflict cannot cause a partial release.
const existing = await Promise.all(packages.map(published))
for (const [index, entry] of platforms.entries()) {
  publish(entry, existing[index])
}
await Promise.all(platforms.map(waitUntilInstallable))
publish(main, existing.at(-1))
await waitUntilInstallable(main)
