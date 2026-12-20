import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'

interface CargoPackage {
    readonly name: string
    readonly version: string
}

interface CargoMetadata {
    readonly packages: readonly CargoPackage[]
    readonly target_directory: string
}

const flags: readonly string[] = ['--locked', '--offline']
const metadata = JSON.parse(execFileSync('cargo', [
    'metadata', ...flags, '--no-deps', '--format-version', '1',
], { encoding: 'utf8' })) as CargoMetadata
const core = metadata.packages.find(({ name }) => name === 'silkr')
assert.ok(core)
const name = `${core.name}-${core.version}`
const archive = join(metadata.target_directory, 'package', `${name}.crate`)
const args: string[] = ['package', ...flags, '-q', '-p', core.name]
if (process.argv.includes('--allow-dirty')) args.push('--allow-dirty')
execFileSync('cargo', args, { stdio: 'inherit' })

function read(file: string): Buffer {
    return execFileSync('tar', ['-xzOf', archive, `${name}/${file}`])
}

// Cargo packages files from the crate directory. Refresh both license copies
// from the workspace root when either original changes.
for (const file of ['LICENSE', 'NOTICE', 'README.md'] as const) {
    assert.ok(read(file).equals(readFileSync(file)), `Packaged ${file} differs from the workspace copy`)
}
const normalize = (text: string): string => text.replaceAll('\r\n', '\n').trim()
const sdk = readFileSync('crates/silkr-oracle/vendor/silk/LICENSE', 'utf8')
assert.ok(normalize(read('NOTICE').toString()).includes(normalize(sdk)), 'Missing SDK license')
const manifest = read('Cargo.toml').toString().split(/\r?\n/)
for (const [key, value] of Object.entries({
    name: core.name,
    version: core.version,
    readme: 'README.md',
    license: 'MIT',
    repository: 'https://github.com/Oppenheymu/Silkr.git',
    'rust-version': '1.88',
})) {
    assert.ok(manifest.includes(`${key} = "${value}"`), `Unexpected packaged ${key}`)
}
const readme = read('README.md').toString()
const rustExamples = (text: string): string[] => Array.from(
    normalize(text).matchAll(/^```rust\n([\s\S]*?)^```$/gm),
    ([, code]) => (code ?? '').trim(),
)
const examples = rustExamples(readme)
const doctests = rustExamples(read('src/lib.rs').toString().replace(/^\/\/! ?/gm, ''))
assert.equal(examples.length, 2, 'Expected both README translations to include the Rust example')
assert.equal(doctests.length, 1, 'Missing the crate-level Rust example')
assert.deepEqual(examples, [doctests[0], doctests[0]], 'README examples differ from the Rust doctest')

const files = execFileSync('tar', ['-tzf', archive], { encoding: 'utf8' }).split(/\r?\n/)
for (const [, target] of readme.matchAll(/\]\(([^)\s]+)\)/g)) {
    if (!target || /^(?:https?:|#)/.test(target)) continue
    const path = target.split('#')[0]?.replace(/^\.\//, '') ?? ''
    assert.ok(files.includes(`${name}/${path}`), `Missing README target: ${path}`)
}
console.log(`Verified metadata, documentation and licenses in ${archive}`)
