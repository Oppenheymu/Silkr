import assert from 'node:assert/strict'
import { execFile } from 'node:child_process'
import { once } from 'node:events'
import { copyFile, mkdtemp, readdir, rm, writeFile } from 'node:fs/promises'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { promisify } from 'node:util'
import { readTarballs } from './npm-tarballs.mjs'

const exec = promisify(execFile)
const { main, platforms } = readTarballs(process.argv[2])
const expected = `@silkr/silkr-${process.argv[3]}`
assert.ok(platforms.some(({ manifest }) => manifest.name === expected))
const { version } = main.manifest
const packages = [main, ...platforms]
const fixture = await mkdtemp(join(tmpdir(), 'silkr-install-'))

const server = createServer((request, response) => {
  const path = decodeURIComponent(new URL(request.url, registry).pathname)
  const archive = packages.find(({ filename }) => path === `/tarballs/${filename}`)
  if (archive) {
    response.setHeader('Content-Type', 'application/octet-stream')
    response.end(archive.data)
    return
  }
  const entry = packages.find(({ manifest }) => path === `/${manifest.name}`)
  if (entry) {
    response.setHeader('Content-Type', 'application/json')
    response.end(JSON.stringify({
      name: entry.manifest.name,
      'dist-tags': { latest: version },
      versions: {
        [version]: {
          ...entry.manifest,
          dist: { integrity: entry.integrity, tarball: `${registry}tarballs/${entry.filename}` },
        },
      },
    }))
    return
  }
  response.writeHead(404).end()
})

server.listen(0, '127.0.0.1')
await once(server, 'listening')
const registry = `http://127.0.0.1:${server.address().port}/`

try {
  await writeFile(join(fixture, 'package.json'), '{"private":true}\n')
  const config = join(fixture, '.npmrc')
  await writeFile(config, `@silkr:registry=${registry}\n`)
  const emptyConfig = join(fixture, 'empty.npmrc')
  await writeFile(emptyConfig, '')
  const { stdout } = await exec(process.execPath, [
    process.env.npm_execpath, 'install', `silkr@${version}`,
    '--registry', registry, '--userconfig', emptyConfig, '--globalconfig', emptyConfig,
    '--cache', join(fixture, 'cache'), '--include=optional', '--ignore-scripts', '--no-audit', '--no-fund',
  ], { cwd: fixture })
  console.log(stdout.trim())

  assert.deepEqual(await readdir(join(fixture, 'node_modules', '@silkr')), [expected.split('/')[1]])
  const { NAPI_RS_NATIVE_LIBRARY_PATH: _override, NAPI_RS_FORCE_WASI: _wasi, ...env } = process.env
  env.NAPI_RS_ENFORCE_VERSION_CHECK = '1'
  await exec(process.execPath, ['-e', "require('silkr')"], { cwd: fixture, env })
  await copyFile('tests/codec.test.ts', join(fixture, 'codec.test.mts'))
  const tests = await exec(process.execPath, ['--test', 'codec.test.mts'], { cwd: fixture, env })
  console.log(`Installed silkr@${version} with ${expected}\n${tests.stdout}`)
} catch (error) {
  console.error(error.stdout ?? '', error.stderr ?? '')
  throw error
} finally {
  server.close()
  await rm(fixture, { recursive: true, force: true })
}
