# Silkr

Silkr is a 100% pure Rust fixed-point SILK v3 audio codec for Node.js,
TypeScript, and Rust, with first-class support for Tencent QQ SILK v3 framing
(`\x02#!SILK_V3`).

## Architecture

- **`silkr-core`**: Pure Rust fixed-point SILK v3 encoder, decoder, packet
  inspector, and container framing. Built with `#![no_std]` (`alloc`),
  `#![forbid(unsafe_code)]`, zero OS/filesystem/C/Node dependencies, and ready
  for `wasm32-unknown-unknown`. Verified bit-for-bit against the Skype SILK SDK
  1.0.9 fixed-point reference across sample rates, bit rates, complexities, DTX,
  and in-band FEC.
- **`silkr-napi` (`crates/silkr-napi`, npm package `silkr`)**: Thin N-API
  bindings over `silkr-core` providing sync and libuv-backed async Node.js APIs.
  Production builds require no C compiler.
- **`silkr-oracle` (`crates/silkr-oracle`)**: Internal, unpublished test crate
  (excluded from `default-members`) compiling the vendored Skype SILK SDK 1.0.9
  for differential parity tests against `silkr-core`. It is never linked into
  production Rust or npm package builds.

## Node.js API

```ts
import { decode, encode, getDuration } from 'silkr'

const silk = await encode(pcm, {
  sampleRate: 24000,
  bitRate: 48000,
  complexity: 2,
  tencentHeader: true,
})
const durationMs = getDuration(silk)
const decodedPcm = await decode(silk, { sampleRate: 24000 })
```

Inputs accept a Node.js `Buffer` or a `Uint8Array` backed by a regular
`ArrayBuffer`. PCM is signed 16-bit little-endian mono. The default PCM rate
is 24 kHz. The encoder defaults to Tencent framing and a 24 kbps active
speech target. The standard header and end marker are enabled with
`tencentHeader: false`.

`encode` and `decode` snapshot the input before running the codec on a libuv
worker. `encodeSync`, `decodeSync`, and `getDuration` run on the calling
thread and read the input view directly. Encoding requires at least 20 ms
of PCM and zero-pads a partial final frame after that. With `useDtx` enabled,
zero-length packets preserve the timeline during silence.
`lossConcealment` controls how the decoder handles those packets and defaults
to `true`. The duration helper counts every 20 ms frame, including frames
inside multi-frame packets.

Codec and framing failures carry a string `code`, such as
`INVALID_HEADER`, `TRUNCATED_PACKET`, or `CORRUPT_PACKET`. SILK packets have
no checksum, so some byte changes can still form valid audio.

## Build and test

```sh
cargo test --locked --workspace
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
rustup target add wasm32-unknown-unknown
cargo check --locked -p silkr-core --target wasm32-unknown-unknown

cd crates/silkr-napi
npm ci
npm run build
npm run typecheck
npm test
```

On Linux musl, build the dynamic Node addon from `crates/silkr-napi` with
`RUSTFLAGS="-C target-feature=-crt-static" npm run build -- --target x86_64-unknown-linux-musl`.

## Five-minute benchmark and QQ samples

After building the addon in `crates/silkr-napi`, run `npm run benchmark` to
generate an input signal and time encoding and decoding at all three target bit
rates. The default output is `artifacts/qq`, with `qq-24kbps.silk`,
`qq-48kbps.silk`, and `qq-64kbps.silk`. All three files use Tencent framing,
complexity 2, and DTX disabled.

To use a five-minute voice recording already formatted as 24 kHz signed
16-bit little-endian mono PCM, run:

```sh
npm run benchmark -- ./voice.pcm ./artifacts/voice
```

## License

Licensed under MIT. The pure Rust codec is derived from the Skype SILK SDK 1.0.9
fixed-point algorithm; see [NOTICE](NOTICE) for the original Skype Limited
copyright notice and BSD-style license terms.
