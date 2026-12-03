# Silkr

Silkr encodes and decodes SILK v3 audio for Node.js and Rust using a pure Rust
fixed-point codec. The vendored Skype SILK 1.0.9 SDK is used for differential tests.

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
npm ci
npm run build
npm run typecheck
npm test
cargo test --locked --workspace
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
rustup target add wasm32-unknown-unknown
cargo check --locked -p silkr-core --target wasm32-unknown-unknown
```

On Linux musl, build the dynamic Node addon with
`RUSTFLAGS="-C target-feature=-crt-static" npm run build -- --target x86_64-unknown-linux-musl`.

## Five-minute benchmark and QQ samples

After building the addon, run `npm run benchmark` to generate an input signal
and time encoding and decoding at all three target bit rates. The default
output is `artifacts/qq`, with `qq-24kbps.silk`, `qq-48kbps.silk`, and `qq-64kbps.silk`.
All three files use Tencent framing, complexity 2, and DTX disabled.

To use a five-minute voice recording already formatted as 24 kHz signed
16-bit little-endian mono PCM, run:

```sh
npm run benchmark -- ./voice.pcm ./artifacts/voice
```

See [NOTICE](NOTICE) for the Skype SILK SDK license terms.
