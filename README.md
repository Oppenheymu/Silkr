# Silkr

[![Verify](https://img.shields.io/github/actions/workflow/status/Oppenheymu/Silkr/verify.yml?style=flat-square&label=verify)](https://github.com/Oppenheymu/Silkr/actions/workflows/verify.yml)&emsp;[![npm](https://img.shields.io/npm/v/silkr?style=flat-square)](https://www.npmjs.com/package/silkr)&emsp;[![License: MIT](https://img.shields.io/badge/license-MIT-blue?style=flat-square)](LICENSE)&emsp;[![MSRV: 1.88](https://img.shields.io/badge/rustc-1.88%2B-orange?style=flat-square)](Cargo.toml)

[中文](#zh-cn)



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

<br>
<br>

---

<br>
<a id="zh-cn"></a>

# Silkr

100% 纯 Rust 定点实现的 SILK v3 音频编解码库，面向 Node.js、TypeScript 与 Rust，原生支持腾讯 QQ SILK v3 封装格式（`\x02#!SILK_V3`）。

- **位级一致**：在各采样率、码率、复杂度、DTX 与带内 FEC 组合下，与 Skype SILK SDK 1.0.9 定点参考实现完成逐位一致性验证。
- **内存安全与可移植**：`silkr-core` 采用 `#![no_std]`（依赖 `alloc`）、`#![forbid(unsafe_code)]`、零外部依赖，支持直接编译至 `wasm32-unknown-unknown`。
- **零 C 工具链**：生产环境的 Rust 与 N-API 构建均不依赖 C 编译器；C 参考实现仅存在于不发布的差分测试 crate 中。

## Workspace 架构

| Crate | 职责范围 | 说明 |
| --- | --- | --- |
| `crates/silkr-core` | 核心定点编码器、解码器、包解析器与容器帧封装 | `#![no_std]`（`alloc`）、`#![forbid(unsafe_code)]`、`wasm32` 就绪 |
| `crates/silkr-napi` | N-API 绑定（`silkr` 及平台包 `@silkr/silkr-*`） | 同步与基于 libuv 的异步接口，零拷贝 `Buffer` / `Uint8Array` |
| `crates/silkr-oracle` | 差分测试基准，编译内置的 Skype SILK SDK 1.0.9 | 排除在 `default-members` 之外，绝不链接进发布产物 |

## 编解码与封装约定

- **PCM 格式**：有符号 16-bit 小端单声道（`s16le`）。编码输入至少需要 20 ms 的 PCM 数据，末尾不足一帧的部分会自动补零。
- **封装格式**：
  - **腾讯格式（`tencentHeader: true`，默认）**：`\x02#!SILK_V3` + 连续的 `[u16le length][payload]`，无尾标。
  - **标准格式（`tencentHeader: false`）**：`#!SILK_V3` + 连续的 `[u16le length][payload]` + `\xff\xff`。
- **DTX / PLC**：启用 `useDtx: true` 时，静音帧会输出零长度数据包以保持时间线连续；`lossConcealment`（默认 `true`）控制解码器遇到零长度包时是否进行丢包补偿合成。
- **完整性**：SILK 数据包本身不包含校验和，因此部分字节被篡改后仍可能解码为合法音频。`getDuration` 会统计每一个 20 ms 帧，包括多帧包内部包含的所有帧。

## Node.js / TypeScript

```sh
npm install silkr
```

预编译二进制覆盖：`win32-x64`、`linux-x64-gnu`、`linux-x64-musl`、`darwin-x64`、`darwin-arm64`。
Node.js 版本要求：`^20.17.0 || ^22.13.0 || >=23.5.0`。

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

输入支持 `Buffer` 或基于常规 `ArrayBuffer` 的 `Uint8Array`。
`encode` / `decode` 会先对输入做快照，再交由 libuv 工作线程执行；`encodeSync` / `decodeSync` / `getDuration` 直接在调用线程运行并直接读取输入视图。

| 函数 | 签名 |
| --- | --- |
| `encode` / `encodeSync` | `(pcm: Uint8Array, options?: EncodeOptions) => Promise<Buffer> \| Buffer` |
| `decode` / `decodeSync` | `(silk: Uint8Array, options?: DecodeOptions) => Promise<Buffer> \| Buffer` |
| `getDuration` | `(silk: Uint8Array) => number`（毫秒） |

### 配置项

| 配置项 | 取值 / 范围 | 默认值 | 适用范围 |
| --- | --- | --- | --- |
| `sampleRate` | `8000 \| 12000 \| 16000 \| 24000 \| 32000 \| 44100 \| 48000` | `24000` | 编码、解码 |
| `bitRate` | `5000..=100000`（bps，有效语音目标码率） | `24000` | 编码 |
| `maxInternalSampleRate` | `8000 \| 12000 \| 16000 \| 24000` | `24000` | 编码 |
| `complexity` | `0 \| 1 \| 2` | `2` | 编码 |
| `useDtx` | `boolean` | `false` | 编码 |
| `useInBandFec` | `boolean` | `false` | 编码 |
| `packetLossPercentage` | `0..=100` | `0` | 编码 |
| `tencentHeader` | `boolean` | `true` | 编码 |
| `lossConcealment` | `boolean` | `true` | 解码 |

### 错误码

编解码或封装错误会抛出带有稳定字符串 `code` 的 `Error`：
`INVALID_OPTION`、`EMPTY_PCM`、`INCOMPLETE_SAMPLE`、`PCM_TOO_SHORT`、`INVALID_HEADER`、`EMPTY_STREAM`、`MISSING_TRAILER`、`TRAILING_DATA`、`TRUNCATED_LENGTH`、`PACKET_TOO_LARGE`、`TRUNCATED_PACKET`、`CORRUPT_PACKET`、`MISSING_PACKET`、`DURATION_OVERFLOW`、`CODEC_ERROR`。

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

## 构建、校验与基准测试

```sh
# Rust workspace 测试、格式化、Lint 与 wasm32 编译检查
cargo test --locked --workspace
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
rustup target add wasm32-unknown-unknown
cargo check --locked -p silkr-core --target wasm32-unknown-unknown

# Node.js 原生扩展构建与测试
cd crates/silkr-napi
npm ci
npm run build
npm run typecheck
npm test
```

在 Linux musl 环境下，请在 `crates/silkr-napi` 目录中构建动态链接扩展：

```sh
RUSTFLAGS="-C target-feature=-crt-static" npm run build -- --target x86_64-unknown-linux-musl
```

### 基准测试与 QQ 样本生成

在 `crates/silkr-napi` 中运行 `npm run benchmark` 会合成一段 5 分钟的测试信号，并分别在 24 / 48 / 64 kbps（腾讯封装、复杂度 2、关闭 DTX）下计时测试编解码性能，默认在 `artifacts/qq` 目录生成 `qq-24kbps.silk`、`qq-48kbps.silk` 与 `qq-64kbps.silk`。

如需使用已有的 24 kHz `s16le` 单声道 PCM 录音文件进行测试：

```sh
npm run benchmark -- ./voice.pcm ./artifacts/voice
```

## 许可证

采用 MIT 许可证。纯 Rust 编解码实现衍生自 Skype SILK SDK 1.0.9 定点算法；原始 Skype Limited 版权声明及 BSD 风格许可条款请参阅 [NOTICE](NOTICE)。
