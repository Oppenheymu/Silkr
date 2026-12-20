# Silkr for WebAssembly

This independent Cargo workspace builds a synchronous WebAssembly adapter over
`silkr-core`. The binary needs no C SDK, native addon, WASI runtime or JavaScript
imports. Use the bundled ES module with a modern browser or Node.js supporting
WebAssembly, BigInt, TextDecoder and Object.hasOwn.

## Build and test

Run from the repository root with Rust 1.88 or later and the default Cargo target directory.

```sh
rustup target add wasm32-unknown-unknown
cargo build --release --locked --manifest-path crates/silkr-wasm/Cargo.toml --target wasm32-unknown-unknown
node crates/silkr-wasm/tests/wasm.test.ts
```

The test executes the built module in Node.js, checks fixed native Rust reference
hashes, and exercises both containers, all supported rates, DTX, PLC, limits and
recovery after errors. The test uses synthetic audio.

## Use in a browser

Serve `lib/index.mjs` and `target/wasm32-unknown-unknown/release/silkr_wasm.wasm` together
in one directory. Load only the trusted module built from this source.
Include the repository's `LICENSE` and `NOTICE` with redistributed copies.

```js
import { createSilkr } from './index.mjs'

const response = await fetch('./silkr_wasm.wasm')
if (!response.ok) throw new Error('Could not load the SILK codec')
const codec = await createSilkr(await response.arrayBuffer())
const pcm = new Uint8Array(960)
const silk = codec.encode(pcm, { sampleRate: 24000, tencentHeader: true })
const decoded = codec.decode(silk, { maxInputBytes: 2048, maxOutputBytes: 960, maxDurationMs: 20 })
console.log(codec.getDuration(silk), decoded.length) // 20, 960
```

In Node.js, pass the bytes from `await readFile(path)` to `createSilkr`. Each
instance owns its memory. The wrapper reads the actual bounds of each `Uint8Array`
or Node.js `Buffer` view, ignoring shadowed length, offset and buffer properties.
Detached, out-of-bounds and `SharedArrayBuffer` views fail with `INVALID_INPUT`.
The wrapper copies the input view and returns an
independent `Uint8Array` for audio output. It releases the exchange buffer after
each call, including failures. WebAssembly linear memory can keep its high-water
size until the instance is collected. Use a worker for long clips.

## API

- `encode(pcm, options?)` accepts nonempty signed little-endian 16-bit mono PCM
  in a `Uint8Array`. It zero-pads the final 20 ms frame, including short inputs.
  Defaults are `sampleRate: 24000`, `bitRate: 24000` (5000 to 100000),
  `maxInternalSampleRate: 24000` (8000, 12000, 16000 or 24000),
  `complexity: 2` (0 to 2), `useDtx: false`, `useInBandFec: false`,
  `packetLossPercentage: 0` (0 to 100) and `tencentHeader: true`.
- `decode(silk, options?)` accepts a standard or Tencent SILK v3 container in a
  `Uint8Array` and returns PCM. Defaults are `sampleRate: 24000` and
  `lossConcealment: true`. A zero-length packet represents one missing frame.
- `getDuration(silk, options?)` inspects the container and returns milliseconds.
  Its only option is `maxInputBytes`.

Supported PCM sample rates are 8000, 12000, 16000, 24000, 32000, 44100 and
48000 Hz. All methods check `maxInputBytes` before copying. Encode and decode
also accept `maxOutputBytes` and `maxDurationMs`. Limits are inclusive,
nonnegative safe integers. Duration includes padding and concealed frames.
SILK byte counts include framing. Omitted limits impose no additional budget.
Set all three when processing untrusted media. Leave room for input and output
copies, codec state and the wasm32 address space.

The wrapper rejects unknown options. Catch errors by their `code` property,
including `INVALID_INPUT`, `INVALID_OPTION`, `LIMIT_EXCEEDED`, `ALLOCATION_FAILED`
and [core codec errors](../silkr-core/src/error.rs). A host allocation failure
or a WebAssembly trap may still surface as a runtime exception.
