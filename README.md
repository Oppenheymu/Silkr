# Silkr

[![Verify](https://github.com/Oppenheymu/Silkr/actions/workflows/verify.yml/badge.svg)](https://github.com/Oppenheymu/Silkr/actions/workflows/verify.yml)
[![npm](https://img.shields.io/npm/v/silkr)](https://www.npmjs.com/package/silkr)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![MSRV: 1.88](https://img.shields.io/badge/rustc-1.88+-orange.svg)](Cargo.toml)

100% pure Rust fixed-point SILK v3 codec for Node.js, TypeScript, and Rust, with native Tencent QQ framing (`\x02#!SILK_V3`).

- **Bit-exact**: Verified against the Skype SILK SDK 1.0.9 fixed-point reference across sample rates, bit rates, complexities, DTX, and in-band FEC.
- **Memory-safe & portable**: `silkr-core` is `#![no_std]` (`alloc`), `#![forbid(unsafe_code)]`, zero external dependencies, and compiles to `wasm32-unknown-unknown`.
- **Zero C toolchain**: Production Rust and N-API builds require no C compiler; the reference C SDK lives strictly inside an unpublished test oracle crate.

## Workspace Architecture

| Crate | Scope | Notes |
| --- | --- | --- |
| `crates/silkr-core` | Core fixed-point encoder, decoder, packet inspector, container framing | `#![no_std]` (`alloc`), `#![forbid(unsafe_code)]`, `wasm32` ready |
| `crates/silkr-napi` | N-API bindings (`silkr`, platform packages `@silkr/silkr-*`) | Sync & libuv-backed async APIs, zero-copy `Buffer` / `Uint8Array` |
| `crates/silkr-oracle` | Differential test oracle compiling vendored Skype SILK SDK 1.0.9 | Excluded from `default-members`, never linked into release artifacts |

## Codec & Framing Contract

- **PCM format**: Signed 16-bit little-endian mono (`s16le`). Encoding requires at least 20 ms of PCM; a partial trailing frame is zero-padded.
- **Framing**:
  - **Tencent (`tencentHeader: true`, default)**: `\x02#!SILK_V3` + repeated `[u16le length][payload]`, no trailer.
  - **Standard (`tencentHeader: false`)**: `#!SILK_V3` + repeated `[u16le length][payload]` + `\xff\xff`.
- **DTX / PLC**: With `useDtx: true`, silence emits zero-length packets to preserve timeline; `lossConcealment` (default `true`) controls synthesis on zero-length packets.
- **Integrity**: SILK frames carry no checksum; arbitrary byte mutations can still decode into valid PCM. `getDuration` counts every 20 ms frame, including frames inside multi-frame packets.

## Node.js / TypeScript

```sh
npm install silkr
```

Prebuilt binaries: `win32-x64`, `linux-x64-gnu`, `linux-x64-musl`, `darwin-x64`, `darwin-arm64`.
Requires Node.js `^20.17.0 || ^22.13.0 || >=23.5.0`.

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

### API

Inputs accept `Buffer` or a `Uint8Array` backed by a regular `ArrayBuffer`.
`encode` / `decode` snapshot the input and execute on a libuv worker thread; `encodeSync` / `decodeSync` / `getDuration` run on the calling thread and read the input view directly.

| Function | Signature |
| --- | --- |
| `encode` / `encodeSync` | `(pcm: Uint8Array, options?: EncodeOptions) => Promise<Buffer> \| Buffer` |
| `decode` / `decodeSync` | `(silk: Uint8Array, options?: DecodeOptions) => Promise<Buffer> \| Buffer` |
| `getDuration` | `(silk: Uint8Array) => number` (milliseconds) |

### Options

| Option | Values / Range | Default | Applies to |
| --- | --- | --- | --- |
| `sampleRate` | `8000 \| 12000 \| 16000 \| 24000 \| 32000 \| 44100 \| 48000` | `24000` | Encode, Decode |
| `bitRate` | `5000..=100000` (bps, active speech target) | `24000` | Encode |
| `maxInternalSampleRate` | `8000 \| 12000 \| 16000 \| 24000` | `24000` | Encode |
| `complexity` | `0 \| 1 \| 2` | `2` | Encode |
| `useDtx` | `boolean` | `false` | Encode |
| `useInBandFec` | `boolean` | `false` | Encode |
| `packetLossPercentage` | `0..=100` | `0` | Encode |
| `tencentHeader` | `boolean` | `true` | Encode |
| `lossConcealment` | `boolean` | `true` | Decode |

### Error Codes

Failures throw an `Error` with a stable string `code`:
`INVALID_OPTION`, `EMPTY_PCM`, `INCOMPLETE_SAMPLE`, `PCM_TOO_SHORT`, `INVALID_HEADER`, `EMPTY_STREAM`, `MISSING_TRAILER`, `TRAILING_DATA`, `TRUNCATED_LENGTH`, `PACKET_TOO_LARGE`, `TRUNCATED_PACKET`, `CORRUPT_PACKET`, `MISSING_PACKET`, `DURATION_OVERFLOW`, `CODEC_ERROR`.

## Rust (`silkr-core`)

```rust
use silkr_core::{
    BitRate, DecodeOptions, EncodeOptions, SampleRate,
    decode_silk, encode_silk, get_duration,
};

let encode_opts = EncodeOptions {
    sample_rate: SampleRate::Hz24000,
    bit_rate: BitRate::try_from(48000)?,
    ..EncodeOptions::default()
};
let silk = encode_silk(&pcm_s16le, encode_opts)?;
let duration_ms = get_duration(&silk)?;
let pcm = decode_silk(&silk, DecodeOptions::default())?;
```

## Build, Verify & Benchmark

```sh
# Rust workspace, lints, and wasm32 check
cargo test --locked --workspace
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
rustup target add wasm32-unknown-unknown
cargo check --locked -p silkr-core --target wasm32-unknown-unknown

# Node.js addon build and tests
cd crates/silkr-napi
npm ci
npm run build
npm run typecheck
npm test
```

On Linux musl, build the dynamic addon from `crates/silkr-napi`:

```sh
RUSTFLAGS="-C target-feature=-crt-static" npm run build -- --target x86_64-unknown-linux-musl
```

### Benchmark & QQ Samples

From `crates/silkr-napi`, `npm run benchmark` synthesizes a 5-minute signal and benchmarks encode/decode at 24 / 48 / 64 kbps (Tencent framing, complexity 2, DTX off), writing `qq-24kbps.silk`, `qq-48kbps.silk`, and `qq-64kbps.silk` to `artifacts/qq`.

To benchmark against an existing 24 kHz `s16le` mono PCM recording:

```sh
npm run benchmark -- ./voice.pcm ./artifacts/voice
```

## License

MIT. The pure Rust codec is derived from the Skype SILK SDK 1.0.9 fixed-point algorithm; see [NOTICE](NOTICE) for the original Skype Limited copyright notice and BSD-style license terms.

---

## 中文说明

Silkr 是基于纯 Rust 定点算法实现的 SILK v3 音频编解码库，面向 Node.js / TypeScript（`silkr`）和 Rust（`silkr-core`），默认支持腾讯 QQ SILK v3 封装格式（`\x02#!SILK_V3`）。

- **位级一致**：以内置但不参与发布构建的 `silkr-oracle`（Skype SILK SDK 1.0.9 定点 C 参考实现）进行差分测试，确保跨采样率、码率、复杂度、DTX 与带内 FEC 行为一致。
- **零 `unsafe` 与无 C 依赖**：核心 crate `silkr-core` 为 `#![no_std]`（依赖 `alloc`）、`#![forbid(unsafe_code)]`、零外部依赖，可直接编译至 `wasm32-unknown-unknown`；生产构建无需 C 编译器。
- **输入输出约束**：PCM 固定为有符号 16-bit 小端单声道（`s16le`），默认采样率 24 kHz，编码至少需要 20 ms 数据（末尾不足一帧自动补零）；默认启用腾讯头且省略 `\xff\xff` 尾标（通过 `tencentHeader: false` 切换为标准格式）。
- **并发与错误模型**：Node.js 异步接口（`encode` / `decode`）会先拷贝输入快照并在 libuv 线程池执行，同步接口与 `getDuration` 直接读取调用线程视图；所有格式或编解码异常均返回稳定字符串 `code`，不会 panic 或崩溃。
