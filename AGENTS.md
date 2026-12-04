# AGENTS.md

## Language Policy

- **User Communication**: Always converse with the user in Simplified Chinese.
- **Repository Artifacts**: Everything written to or associated with the repository MUST be in English. This includes source comments, doc comments (`///`, JSDoc), identifiers, error messages, test names, commit messages, PR descriptions, README, and documentation.
- **Formatting Hygiene**: Never use emojis in code, comments, documentation, or commit messages.

## Project Overview

`Silkr` is a high-performance SILK v3 audio codec library for Node.js/TypeScript (npm package `silkr`, platform binaries under `@silkr/silkr-*`) and Rust, with first-class support for Tencent QQ SILK v3 framing (`\x02#!SILK_V3`).

### Architecture

Maintain strict Cargo workspace separation:

1. `crates/silkr-core`:
   - Pure Rust, `#![no_std]` with `extern crate alloc`, `#![forbid(unsafe_code)]`, and zero external dependencies.
   - Owns Tencent SILK v3 container framing (`\x02#!SILK_V3` header, 2-byte little-endian frame length prefix, omitting standard `\xff\xff` trailer when Tencent mode is enabled), strongly typed configuration/error models, and the pure-Rust fixed-point SILK v3 encoder/decoder.
   - Zero OS, filesystem, or Node.js dependencies to guarantee `wasm32` compatibility.

2. `crates/silkr-napi` (`publish = false`, npm package `silkr`):
   - Thin `napi-rs` binding layer over `silkr-core`, together with the npm package manifest, TypeScript definitions, tests, and release scripts.
   - Exposes both synchronous (`encodeSync`, `decodeSync`) and non-blocking `AsyncTask` (`encode`, `decode`) APIs using zero-copy `Buffer` / `Uint8Array` transfers.
   - Preserve exact npm metadata for OIDC Trusted Publishers provenance validation: `name`: `"silkr"`, `napi.binaryName`: `"silkr"`, `napi.packageName`: `"@silkr/silkr"`, `repository.url`: exact GitHub casing (`Silkr.git`), and `repository.directory`: `"crates/silkr-napi"`.

3. `crates/silkr-oracle` (`publish = false`, excluded from `default-members`):
   - Compiles the vendored Skype SILK SDK v1.0.9 (FIX / fixed-point implementation under `crates/silkr-oracle/vendor/silk/`) via the `cc` crate.
   - All FFI `unsafe` code MUST be strictly isolated inside this crate.
   - Serves strictly as the bit-exact reference oracle and hosts differential parity tests against `silkr-core`.

## Engineering Standards

- **Rust Safety & Modularity**:
  - `silkr-core` must enforce `#![forbid(unsafe_code)]`.
  - Every `unsafe` block in `silkr-oracle` or `silkr-napi` must carry an explicit `// SAFETY:` comment explaining the invariant.
  - When porting fixed-point C macros to Rust, preserve exact two's-complement wrapping/saturation semantics (`wrapping_*`, `saturating_*`, explicit `i64` widening) and verify bit-exact parity against `silkr-oracle`.
  - Keep source files modular and concise (target under 300 lines per file where practical).
- **TypeScript Strictness**:
  - Zero `any`, zero duck-typed `Record<string, unknown>`, and strict explicit types across public APIs and tests.
- **Real Behavioral Testing**:
  - Never write mock-heavy unit tests (`vi.mock` stubs) that bypass codec execution.
  - All tests must exercise real PCM and SILK byte streams (silence, sine waves, white noise, multi-sample-rate audio, sub-frame short inputs, and truncated/corrupted payloads).
  - Malformed SILK input must return structured errors and never panic or segfault.
- **Tooling & Governance**:
  - Do not weaken, disable, or bypass linter, formatter, or compiler rules without asking the user first.
- **Licensing & Attribution**:
  - Outer project license is MIT.
  - Preserve the original Skype SILK SDK v1.0.9 BSD-style copyright notice and license terms in `NOTICE` and inside the vendored C directory.

## Verification Commands

Run the relevant checks locally before completing code changes. To keep agent context concise, prefer quiet flags and scoped runs during iteration, and run full workspace checks before finishing:

- **Rust workspace**:
  - `cargo fmt --all -- --check`
  - `cargo clippy -q --locked --workspace --all-targets -- -D warnings`
  - `cargo test -q --locked --workspace`
- **Portable core (`wasm32`)**:
  - `cargo check -q --locked -p silkr-core --target wasm32-unknown-unknown`
- **Node.js / TypeScript package** (inside `crates/silkr-napi`):
  - `npm run --silent build`
  - `npm run --silent typecheck`
  - `npm run --silent test` (or `npm run --silent test:verbose` when diagnosing failures)
  - Ensure generated declarations (`lib/native.d.cts`) are committed and clean when public N-API signatures change.
- **Output & Context Hygiene**:
  - Use quiet flags (`-q` / `--quiet` for Cargo, `--silent` for npm) so build progress does not flood context.
  - During iteration, target the affected crate or test (`-p <crate>`, test filter) before running full workspace verification.
  - When a command produces verbose output or fails, inspect only the relevant error lines or tail summary instead of dumping full logs.

## Git & CI Hygiene

- **Commit Messages**: Use Conventional Commits in English (for example, `feat(core): ...`, `fix(napi): ...`, `docs: ...`, `chore(release): ...`).
- **CI Triggers**:
  - `Verify` runs on `push` to `main` and on `pull_request`, automatically skipping doc-only changes (`**.md`, `docs/**`, `LICENSE`, `NOTICE`) and canceling superseded runs on the same ref.
  - `npm packages` runs only on `v*` tags and manual `workflow_dispatch`.
- **Skipping CI on Trivial Commits**: For documentation-only, comment-only, or non-functional housekeeping commits that do not affect build or runtime behavior, append `[skip ci]` to the commit message to avoid unnecessary GitHub Actions runs.
