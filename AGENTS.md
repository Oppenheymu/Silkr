# AGENTS.md

## Language Policy

- **User Communication**: Always converse with the user in Simplified Chinese.
- **Repository Artifacts**: Everything written to or associated with the repository MUST be in English. This includes source comments, doc comments (`///`, JSDoc), identifiers, error messages, test names, commit messages, PR descriptions, README, and documentation.
- **Formatting Hygiene**: Never use emojis in code, comments, documentation, or commit messages.

## Project Overview

`Silkr` is a high-performance SILK v3 audio codec library for Node.js/TypeScript (npm package `silkr`, platform binaries under `@silkr/silkr-*`) and Rust, with first-class support for Tencent QQ SILK v3 framing (`\x02#!SILK_V3`).

### Architecture (Route C: Incremental Rust Migration)

Maintain a strict Cargo Workspace separation:

1. `crates/silkr-sys` (`publish = false` initially):
   - Compiles vendored Skype SILK SDK v1.0.9 (FIX / fixed-point implementation) via the `cc` crate.
   - All FFI `unsafe` code MUST be strictly isolated inside this crate.
   - Serves as the Phase 1 production engine and the bit-exact reference oracle for Phase 2+ pure-Rust module migration.
   - Ensure encoder/decoder instances hold no shared mutable global state so instances can safely run on `libuv` worker threads.

2. `crates/silkr-core`:
   - Pure Rust, `#![no_std]` with `extern crate alloc`, and `#![forbid(unsafe_code)]`.
   - Owns Tencent SILK v3 container framing (`\x02#!SILK_V3` header, 2-byte little-endian frame length prefix, omitting standard `\xff\xff` trailer when Tencent mode is enabled), strongly typed configuration/error models, and incrementally ported pure-Rust fixed-point DSP modules.
   - Zero OS, filesystem, or Node.js dependencies to guarantee future `wasm32` compatibility.

3. `crates/silkr-napi` (`publish = false`):
   - Thin `napi-rs` binding layer over `silkr-core` / `silkr-sys`.
   - Exposes both synchronous (`encodeSync`, `decodeSync`) and non-blocking `AsyncTask` (`encode`, `decode`) APIs using zero-copy `Buffer` / `Uint8Array` transfers.

4. Root npm Package (`silkr`):
   - `name`: `"silkr"`
   - `napi.binaryName`: `"silkr"`
   - `napi.packageName`: `"@silkr/silkr"`
   - `repository.url`: Preserve exact GitHub casing (`Silkr.git`) for npm OIDC Trusted Publishers provenance validation.

## Engineering Standards

- **Rust Safety & Modularity**:
  - `silkr-core` must enforce `#![forbid(unsafe_code)]`.
  - Every `unsafe` block in `silkr-sys` or `silkr-napi` must carry an explicit `// SAFETY:` comment explaining the invariant.
  - When porting fixed-point C macros to Rust, preserve exact two's-complement wrapping/saturation semantics (`wrapping_*`, `saturating_*`, explicit `i64` widening) and verify bit-exact parity against `silkr-sys`.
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