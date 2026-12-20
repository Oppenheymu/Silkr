import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { readFileSync, readdirSync } from 'node:fs'
import { join, resolve } from 'node:path'

interface PlatformRule {
    readonly os: readonly string[]
    readonly cpu: readonly string[]
    readonly libc?: readonly string[]
}

export interface RepositoryField {
    readonly type: string
    readonly url: string
    readonly directory?: string
}

export interface PublishConfig {
    readonly access: string
    readonly registry: string
}

export interface TarballManifest {
    readonly name: string
    readonly version: string
    readonly license: string
    readonly engines: { readonly node: string }
    readonly repository: RepositoryField
    readonly publishConfig: PublishConfig
    readonly main?: string
    readonly os?: readonly string[]
    readonly cpu?: readonly string[]
    readonly libc?: readonly string[]
    readonly optionalDependencies?: Readonly<Record<string, string>>
}

export interface TarballEntry {
    readonly filename: string
    readonly path: string
    readonly data: Buffer
    readonly integrity: string
    readonly manifest: TarballManifest
}

export interface ReleaseTarballs {
    readonly main: TarballEntry
    readonly platforms: readonly TarballEntry[]
}

const rules: Readonly<Record<string, PlatformRule>> = {
    'darwin-arm64': { os: ['darwin'], cpu: ['arm64'] },
    'darwin-x64': { os: ['darwin'], cpu: ['x64'] },
    'linux-arm64-gnu': { os: ['linux'], cpu: ['arm64'], libc: ['glibc'] },
    'linux-arm64-musl': { os: ['linux'], cpu: ['arm64'], libc: ['musl'] },
    'linux-x64-gnu': { os: ['linux'], cpu: ['x64'], libc: ['glibc'] },
    'linux-x64-musl': { os: ['linux'], cpu: ['x64'], libc: ['musl'] },
    'win32-arm64-msvc': { os: ['win32'], cpu: ['arm64'] },
    'win32-x64-msvc': { os: ['win32'], cpu: ['x64'] },
}

export const registry = 'https://registry.npmjs.org/'

export function localPlatform(): string {
    let libc: string | undefined
    if (process.platform === 'linux') {
        const report = process.report.getReport()
        assert.ok('header' in report && typeof report.header === 'object' && report.header !== null)
        const { header } = report
        libc = 'glibcVersionRuntime' in header && typeof header.glibcVersionRuntime === 'string' ? 'glibc' : 'musl'
    }
    const platform = Object.keys(rules).find((key) => {
        const rule = rules[key]
        return rule?.os[0] === process.platform && rule.cpu[0] === process.arch && rule.libc?.[0] === libc
    })
    assert.ok(platform, `Unsupported platform: ${process.platform} ${process.arch}`)
    return platform
}

export function readLocalTarballs(platform = localPlatform()): ReleaseTarballs {
    return inspect(join('artifacts/npm-local/tarballs', platform), [platform])
}

export function readTarballs(directory: string): ReleaseTarballs {
    return inspect(directory, Object.keys(rules))
}

function inspect(directory: string, required: readonly string[]): ReleaseTarballs {
    const packages = new Map<string, TarballEntry>()
    for (const filename of readdirSync(directory).filter((file) => file.endsWith('.tgz'))) {
        const path = resolve(directory, filename)
        const data = readFileSync(path)
        const integrity = 'sha512-' + createHash('sha512').update(data).digest('base64')
        const manifest = JSON.parse(execFileSync('tar', [
            '-xzOf', '-', 'package/package.json',
        ], { input: data, encoding: 'utf8' })) as TarballManifest
        assert.equal(manifest.repository.url, 'https://github.com/Oppenheymu/Silkr.git')
        assert.equal(manifest.repository.directory, 'crates/silkr-napi')
        assert.equal(manifest.license, 'MIT')
        for (const file of ['LICENSE', 'NOTICE']) {
            const content = execFileSync('tar', ['-xzOf', '-', `package/${file}`], { input: data })
            // Release tarballs originate on Linux, while Windows checkouts may use CRLF.
            const source = readFileSync(join('../..', file), 'utf8')
            assert.equal(content.toString().replaceAll('\r\n', '\n'), source.replaceAll('\r\n', '\n'),
                `${filename}: incorrect ${file}`)
        }
        assert.deepEqual(manifest.publishConfig, { access: 'public', registry })
        assert.ok(!packages.has(manifest.name), `Duplicate tarball for ${manifest.name}`)
        packages.set(manifest.name, { filename, path, data, integrity, manifest })
    }

    const main = packages.get('silkr')
    assert.ok(main, 'Missing the silkr tarball')
    assert.equal(main.manifest.main, 'lib/index.cjs')
    assert.equal(main.manifest.engines.node, '^20.17.0 || ^22.13.0 || >=23.5.0')
    const { version, optionalDependencies } = main.manifest
    assert.equal(packages.size, 1 + required.length)
    const expected: Record<string, string> = {}
    const platforms: TarballEntry[] = []
    for (const platform of required) {
        const rule = rules[platform]
        assert.ok(rule)
        const name = `@silkr/silkr-${platform}`
        const entry = packages.get(name)
        assert.ok(entry, `Missing the ${name} tarball`)
        const { os, cpu, libc, main: binary } = entry.manifest
        assert.deepEqual({ os, cpu, libc }, { libc: undefined, ...rule }, name)
        assert.equal(binary, `silkr.${platform}.node`)
        assert.equal(entry.manifest.version, version, name)
        assert.deepEqual(entry.manifest.engines, main.manifest.engines)
        expected[name] = version
        platforms.push(entry)
    }
    assert.deepEqual(optionalDependencies, expected)
    return { main, platforms }
}
