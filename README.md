# Silkr

[![Verify](https://img.shields.io/github/actions/workflow/status/Oppenheymu/Silkr/verify.yml?style=flat-square&label=verify)](https://github.com/Oppenheymu/Silkr/actions/workflows/verify.yml)&emsp;[![crates.io](https://img.shields.io/crates/v/silkr?style=flat-square)](https://crates.io/crates/silkr)&emsp;[![npm](https://img.shields.io/npm/v/silkr?style=flat-square)](https://www.npmjs.com/package/silkr)&emsp;[![wasm](https://img.shields.io/npm/v/@silkr/wasm?style=flat-square&label=wasm)](https://www.npmjs.com/package/@silkr/wasm)&emsp;[![License: MIT](https://img.shields.io/badge/license-MIT-blue?style=flat-square)](LICENSE)&emsp;[![MSRV: 1.88](https://img.shields.io/badge/rustc-1.88%2B-orange?style=flat-square)](https://github.com/Oppenheymu/Silkr/blob/main/Cargo.toml)

[中文](#zh-cn)



100% pure Rust fixed-point SILK v3 codec for Node.js, TypeScript, and Rust, with native Tencent QQ framing (`\x02#!SILK_V3`).

- **Bit-exact** for valid packets in the SDK differential suite. When the Skype SDK advertises LBRR that cannot fit, Silkr emits the main audio with a valid final symbol.
- **Memory-safe & portable**: `silkr` is `#![no_std]` (`alloc`), `#![forbid(unsafe_code)]`, zero external dependencies, and compiles to `wasm32-unknown-unknown`.
- **Zero C toolchain**: Production Rust and N-API builds require no C compiler; the reference C SDK lives strictly inside an unpublished test oracle crate.

## Workspace Architecture

| Crate | Scope | Notes |
| --- | --- | --- |
| `crates/silkr` | Core fixed-point encoder, decoder, packet inspector, container framing | `#![no_std]` (`alloc`), `#![forbid(unsafe_code)]`, `wasm32` ready |
| `crates/silkr-napi` | N-API bindings (`silkr`, platform packages `@silkr/silkr-*`) | Sync & libuv-backed async APIs, borrowed sync input, copied async input |
| `crates/silkr-wasm` | Standalone WebAssembly package (`@silkr/wasm`) | Zero-import `wasm32-unknown-unknown` build with TypeScript definitions |
| `crates/silkr-oracle` | Differential test oracle compiling vendored Skype SILK SDK 1.0.9 | Excluded from `default-members`, never linked into release artifacts |

## Codec & Framing Contract

- **PCM format**: Signed 16-bit little-endian mono (`s16le`). Node requires at least 20 ms. Rust accepts one complete sample. Both zero-pad a partial trailing frame.
- **Framing**:
  - **Tencent (`tencentHeader: true`, default)**: `\x02#!SILK_V3` + repeated `[u16le length][payload]`, no trailer.
  - **Standard (`tencentHeader: false`)**: `#!SILK_V3` + repeated `[u16le length][payload]` + `\xff\xff`.
- **DTX / PLC**: With `useDtx: true`, silence emits zero-length packets to preserve timeline; `lossConcealment` (default `true`) controls synthesis on zero-length packets.
- **Integrity**: SILK frames carry no checksum; arbitrary byte mutations can still decode into valid PCM. `getDuration` counts every 20 ms frame, including frames inside multi-frame packets.

## Node.js / TypeScript

```sh
npm install silkr
```

Prebuilt binaries cover Windows x64/arm64, macOS x64/arm64, and Linux x64/arm64 (GNU and musl).
For WebAssembly environments, install `@silkr/wasm`.
Requires Node.js `^20.17.0 || ^22.13.0 || >=23.5.0`.

```ts
import { decode, encode, getDuration } from 'silkr'

const pcm = new Uint8Array(960)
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
| `encode` / `encodeSync` | `AsyncEncodeOptions` for `Promise<Buffer>`, `EncodeOptions` for `Buffer` |
| `decode` / `decodeSync` | `AsyncDecodeOptions` for `Promise<Buffer>`, `DecodeOptions` for `Buffer` |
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

### Resource limits and cancellation

`maxInputBytes`, `maxOutputBytes` and `maxDurationMs` are inclusive, nonnegative safe integers.
They default to unlimited. A zero limit allows zero units. Bytes include SILK headers,
lengths and trailers. Padded frames and concealed losses count toward duration.
Each 20 ms counts as one frame, so a duration cap also bounds frame count.
Input limits apply before an async snapshot. Decoding checks the budget before synthesis
of each frame. Encoding checks the known minimum file size and each encoded packet.
Limits cover logical data per operation. Reserve extra memory for internal buffers, buffer
capacity, JS inputs, snapshots and concurrent work. Bound concurrency separately.
Large variable-size buffers use fallible reservations where possible. Process-wide
out-of-memory conditions can still terminate a host.

Only `encode` and `decode` take an optional `signal: AbortSignal`. For example,
`await decode(silk, { maxInputBytes: 1048576, maxDurationMs: 60000, maxOutputBytes: 2880000, signal: controller.signal })`
uses an `AbortController`. Cancellation frees a queued snapshot, stops worker processing
at packet boundaries and rejects with `ABORTED` without waiting for a free worker.
Already settled results stay unchanged.

### Streaming, inspection and WAV

Use `encodeStream(source, options)` or `decodeStream(source, options)` with an iterable
or async iterable of byte chunks, including a Node readable. Each async iterator pulls on
demand and runs synchronous packet work on the caller thread. The encoder accepts
`framesPerPacket` from 1 to 5 (default 1). The final packet can contain fewer frames.
Limits are cumulative. Stop iteration to release the codec. The iterator works with Node pipelines.

```ts
import { Readable } from 'node:stream'
import { pipeline } from 'node:stream/promises'
import { createReadStream, createWriteStream } from 'node:fs'
import { encodeStream } from 'silkr'

const packets = encodeStream(createReadStream('voice.pcm'), { framesPerPacket: 3 })
await pipeline(Readable.from(packets), createWriteStream('voice.silk'))
```

For manual control, construct `new SilkEncoder(options)` or `new SilkDecoder(options)`.
Consume each `write(chunk)` iterator fully before mutating the chunk or calling another
method. Only the current chunk and a bounded packet buffer are needed. `flush()` returns
complete pending frames and keeps any partial frame or sample. Decoders emit each
packet immediately. `finish()` returns the final bytes, checks the tail and closes.
`close()` discards pending input. Errors and abandoned writes close the stream.
`reset()` reopens it with fresh history and the original options. Discard earlier output
if a later chunk fails.

`inspect(silk)` returns `container` (`tencent` or `standard`), `durationMs`,
`packetCount`, `frameCount`, `emptyPacketCount`, `internalSampleRates` in first-seen
order, `rateChanges` across received packets and counts of actual redundant payloads
(`lbrrDelayOnePackets`, `lbrrDelayTwoPackets`). Missing frames have no observed rate.
The source PCM rate, target bit rate and encoder settings cannot be reconstructed.

`wavToPcm(wav)` returns `{ pcm, sampleRate }` with a borrowed PCM view.
`pcmToWav(pcm, sampleRate)` copies samples into a new WAV. Both support only
little-endian RIFF/WAVE mono signed 16-bit integer PCM at the listed rates.
The reader requires one PCM format chunk before one nonempty data chunk,
valid lengths and word padding. It skips unknown chunks.

### Error codes

Use `isSilkrError(error)` to narrow to `SilkrError` with a `SilkrErrorCode`.
Synchronous calls throw and async calls reject. Unknown option keys are ignored.
Omitted or undefined values use defaults. Nulls, invalid field types, unsupported
views, detached arrays and shared buffers are rejected.

| Condition | Codes |
| --- | --- |
| Arguments or stream state | `INVALID_INPUT`, `INVALID_OPTION`, `INVALID_STATE` |
| Empty, odd-length or short PCM | `EMPTY_PCM`, `INCOMPLETE_SAMPLE`, `PCM_TOO_SHORT` |
| Header or stream termination | `INVALID_HEADER`, `EMPTY_STREAM`, `MISSING_TRAILER`, `TRAILING_DATA` |
| Packet length or payload | `TRUNCATED_LENGTH`, `PACKET_TOO_LARGE`, `TRUNCATED_PACKET`, `CORRUPT_PACKET` |
| Loss with PLC disabled | `MISSING_PACKET` |
| Budget, allocation or cancellation | `LIMIT_EXCEEDED`, `ALLOCATION_FAILED`, `ABORTED` |
| Arithmetic overflow or codec failure | `DURATION_OVERFLOW`, `CODEC_ERROR` |
| Malformed or unsupported WAV | `INVALID_WAV`, `UNSUPPORTED_WAV` |

## Rust (`silkr`)

```rust
use silkr::{BitRate, DecodeOptions, EncodeOptions, SampleRate, decode_silk, duration_ms, encode_silk};

fn main() -> Result<(), silkr::Error> {
    let options = EncodeOptions {
        sample_rate: SampleRate::Hz24000,
        bit_rate: BitRate::try_from(48000)?,
        ..EncodeOptions::default()
    };
    let pcm_s16le = [0_u8; 960];
    let silk = encode_silk(&pcm_s16le, options)?;
    assert_eq!(duration_ms(&silk)?, 20);
    let pcm = decode_silk(&silk, DecodeOptions::default())?;
    assert_eq!(pcm.len(), pcm_s16le.len());
    Ok(())
}
```

`duration_ms` uses the built-in inspector. Use `get_duration(input, count_frames)`
to supply a custom packet inspector. Pass `Limits` to `encode_silk_with_limits`
or `decode_silk_with_limits` for the same budgets as Node. The `_controlled` variants
also accept a cancellation predicate. Existing whole-file functions remain unlimited.

For stateful multi-frame DTX, pass the result of `Encoder::encode_packet_with_info`
to `Writer::write_encoded_packet`. A suppressed packet expands to one zero-length
entry per frame. The raw SDK-style `encode_packet` discards that timing information.
`Writer::push(&[])` always represents one 20 ms gap.

## Build, Verify & Benchmark

Use Rust 1.88 or newer and Node 24 for development, including TypeScript scripts.
The npm runtime ranges above apply to consumers of the compiled packages.
The [standalone WebAssembly adapter](https://github.com/Oppenheymu/Silkr/tree/main/crates/silkr-wasm)
builds separately from the native workspace.

```sh
# Rust workspace, lints, and wasm32 check
cargo test --locked --workspace
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
rustup target add wasm32-unknown-unknown
cargo check --locked -p silkr --target wasm32-unknown-unknown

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

Run `node scripts/performance.ts` in `crates/silkr-napi` for repeated release timings.
The [measurement notes](https://github.com/Oppenheymu/Silkr/blob/main/docs/performance.md)
describe the baseline and profiling method.

The benchmark generates synthetic Tencent-framed data. Oracle fixtures use the SDK
or Rust-generated payloads. Neither establishes QQ client provenance.
After building, run `node scripts/check-qq.ts /path/to/directory` from `crates/silkr-napi`
on authorized, privacy-cleared QQ exports. Alternatively set `SILKR_QQ_DIR`.
The local check reads regular .silk, .slk and .amr files directly in that directory.
It requires Tencent SILK framing, checks packet metadata and duration, and verifies
decoded sample counts at every output rate. The tool caps each file at 32 MiB and
ten minutes. Keep recordings outside the repository. It does not upload samples
or establish their provenance, original PCM rate or perceptual quality.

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

- **SDK compatibility** applies to valid packets. Silkr omits an oversized LBRR suffix and corrects its termination symbol.
- **内存安全与可移植**：`silkr` 采用 `#![no_std]`（依赖 `alloc`）、`#![forbid(unsafe_code)]`、零外部依赖，支持直接编译至 `wasm32-unknown-unknown`。
- **零 C 工具链**：生产环境的 Rust 与 N-API 构建均不依赖 C 编译器；C 参考实现仅存在于不发布的差分测试 crate 中。

## Workspace 架构

| Crate | 职责范围 | 说明 |
| --- | --- | --- |
| `crates/silkr` | 核心定点编码器、解码器、包解析器与容器帧封装 | `#![no_std]`（`alloc`）、`#![forbid(unsafe_code)]`、`wasm32` 就绪 |
| `crates/silkr-napi` | N-API 绑定（`silkr` 及平台包 `@silkr/silkr-*`） | Borrowed sync input, copied async input |
| `crates/silkr-wasm` | 独立 WebAssembly 包（`@silkr/wasm`） | 零导入 `wasm32-unknown-unknown` 构建与 TypeScript 类型声明 |
| `crates/silkr-oracle` | 差分测试基准，编译内置的 Skype SILK SDK 1.0.9 | 排除在 `default-members` 之外，绝不链接进发布产物 |

## 编解码与封装约定

- **PCM 格式**：有符号 16-bit 小端单声道（`s16le`）。Node requires at least 20 ms. Rust accepts one complete sample. Both zero-pad a partial trailing frame.
- **封装格式**：
  - **腾讯格式（`tencentHeader: true`，默认）**：`\x02#!SILK_V3` + 连续的 `[u16le length][payload]`，无尾标。
  - **标准格式（`tencentHeader: false`）**：`#!SILK_V3` + 连续的 `[u16le length][payload]` + `\xff\xff`。
- **DTX / PLC**：启用 `useDtx: true` 时，静音帧会输出零长度数据包以保持时间线连续；`lossConcealment`（默认 `true`）控制解码器遇到零长度包时是否进行丢包补偿合成。
- **完整性**：SILK 数据包本身不包含校验和，因此部分字节被篡改后仍可能解码为合法音频。`getDuration` 会统计每一个 20 ms 帧，包括多帧包内部包含的所有帧。

## Node.js / TypeScript

```sh
npm install silkr
```

预编译平台覆盖 Windows x64/arm64、macOS x64/arm64 以及 Linux x64/arm64（GNU 与 musl）。
WebAssembly 环境可安装独立包 `@silkr/wasm`。
Node.js 版本要求：`^20.17.0 || ^22.13.0 || >=23.5.0`。

```ts
import { decode, encode, getDuration } from 'silkr'

const pcm = new Uint8Array(960)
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
| `encode` / `encodeSync` | `AsyncEncodeOptions` for `Promise<Buffer>`, `EncodeOptions` for `Buffer` |
| `decode` / `decodeSync` | `AsyncDecodeOptions` for `Promise<Buffer>`, `DecodeOptions` for `Buffer` |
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

See [error codes](#error-codes), [resource limits](#resource-limits-and-cancellation) and [streaming](#streaming-inspection-and-wav).

## Rust (`silkr`)

```rust
use silkr::{BitRate, DecodeOptions, EncodeOptions, SampleRate, decode_silk, duration_ms, encode_silk};

fn main() -> Result<(), silkr::Error> {
    let options = EncodeOptions {
        sample_rate: SampleRate::Hz24000,
        bit_rate: BitRate::try_from(48000)?,
        ..EncodeOptions::default()
    };
    let pcm_s16le = [0_u8; 960];
    let silk = encode_silk(&pcm_s16le, options)?;
    assert_eq!(duration_ms(&silk)?, 20);
    let pcm = decode_silk(&silk, DecodeOptions::default())?;
    assert_eq!(pcm.len(), pcm_s16le.len());
    Ok(())
}
```

## 构建、校验与基准测试

```sh
# Rust workspace 测试、格式化、Lint 与 wasm32 编译检查
cargo test --locked --workspace
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
rustup target add wasm32-unknown-unknown
cargo check --locked -p silkr --target wasm32-unknown-unknown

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
