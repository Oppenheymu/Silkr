import assert from 'node:assert/strict'
import { execFile } from 'node:child_process'
import { once } from 'node:events'
import { mkdtemp, readdir, readFile, rm, writeFile } from 'node:fs/promises'
import { stripTypeScriptTypes } from 'node:module'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { promisify } from 'node:util'
import { localPlatform, readLocalTarballs, readTarballs } from './npm-tarballs.ts'

interface ExecFailure {
    readonly stdout?: string | Buffer
    readonly stderr?: string | Buffer
}

function hasExecOutput(error: unknown): error is ExecFailure {
    return typeof error === 'object' && error !== null && ('stdout' in error || 'stderr' in error)
}

const exec = promisify(execFile)
const tarballDir = process.argv[2]
const local = tarballDir === '--local'
const platform = local ? localPlatform() : process.argv[3]
const runtime = process.env.SILKR_RUNTIME_NODE ?? process.execPath
const npmExecPath = process.env.SILKR_RUNTIME_NPM ?? process.env.npm_execpath
assert.ok(tarballDir, 'Expected tarball directory argument')
assert.ok(platform, 'Expected target platform argument')
assert.ok(npmExecPath, 'Expected npm_execpath to be set by npm')

const { main, platforms } = local ? readLocalTarballs() : readTarballs(tarballDir)
const expected = `@silkr/silkr-${platform}`
assert.ok(platforms.some(({ manifest }) => manifest.name === expected))
const { version } = main.manifest
const packages = [main, ...platforms]
const fixture = await mkdtemp(join(tmpdir(), 'silkr-install-'))

let registry = ''
const server = createServer((request, response) => {
    const path = decodeURIComponent(new URL(request.url ?? '/', registry).pathname)
    const archive = packages.find(({ filename }) => path === `/tarballs/${filename}`)
    if (archive !== undefined) {
        response.setHeader('Content-Type', 'application/octet-stream')
        response.end(archive.data)
        return
    }
    const entry = packages.find(({ manifest }) => path === `/${manifest.name}`)
    if (entry !== undefined) {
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
const address = server.address()
assert.ok(address !== null && typeof address !== 'string', 'Expected TCP server address')
registry = `http://127.0.0.1:${address.port}/`

try {
    await writeFile(join(fixture, 'package.json'), '{"private":true}\n')
    const config = join(fixture, '.npmrc')
    await writeFile(config, `@silkr:registry=${registry}\n`)
    const { stdout } = await exec(runtime, [
        npmExecPath, 'install', `silkr@${version}`,
        '--registry', registry, '--userconfig', join(fixture, 'user.npmrc'),
        '--globalconfig', join(fixture, 'global.npmrc'),
        '--cache', join(fixture, 'cache'), '--include=optional', '--ignore-scripts', '--no-audit', '--no-fund',
    ], { cwd: fixture })
    console.log(stdout.trim())

    const expectedPackageName = expected.split('/')[1]
    assert.ok(expectedPackageName, 'Expected scoped platform package name')
    assert.deepEqual(await readdir(join(fixture, 'node_modules', '@silkr')), [expectedPackageName])
    const { NAPI_RS_NATIVE_LIBRARY_PATH: _override, NAPI_RS_FORCE_WASI: _wasi, ...env } = process.env
    env.NAPI_RS_ENFORCE_VERSION_CHECK = '1'
    const loaded = await exec(runtime, ['-e', "require('silkr'); console.log(process.version, process.arch)"], { cwd: fixture, env })
    console.log('Loaded the native package on', loaded.stdout.trim())
    // Strip on the development runtime so the consumer can run the same suite on Node 20.
    const sources = (await readdir('tests')).filter((file) => file.endsWith('.test.ts')).sort()
    assert.ok(sources.includes('codec.test.ts'), 'Missing codec tests')
    const files = await Promise.all(sources.map(async (source) => {
        const file = source.replace(/\.ts$/, '.mjs')
        const text = await readFile(join('tests', source), 'utf8')
        await writeFile(join(fixture, file), stripTypeScriptTypes(text))
        return file
    }))
    const tests = await exec(runtime, ['--test', ...files], { cwd: fixture, env })
    console.log(`Installed silkr@${version} with ${expected}\n${tests.stdout}`)
    const readme = await readFile(join(fixture, 'node_modules', 'silkr', 'README.md'), 'utf8')
    const examples = [...readme.matchAll(/^```ts\r?\n([\s\S]*?)^```\r?$/gm)]
    assert.ok(examples.length > 0, 'Missing Node examples')
    await writeFile(join(fixture, 'voice.pcm'), Buffer.alloc(960))
    for (const [, source] of examples) {
        assert.ok(source)
        await writeFile(join(fixture, 'example.mjs'), stripTypeScriptTypes(source))
        await exec(runtime, ['example.mjs'], { cwd: fixture, env })
    }
    console.log(`Verified ${examples.length} packaged README examples`)
} catch (error: unknown) {
    if (hasExecOutput(error)) {
        console.error(error.stdout ?? '', error.stderr ?? '')
    }
    throw error
} finally {
    server.close()
    await rm(fixture, { recursive: true, force: true })
}
