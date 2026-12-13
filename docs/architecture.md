# Codec architecture

Keep this guide within 60 lines. Track the sequence in [migration-status.md](migration-status.md).

## Crate boundaries

- `silkr-core` owns framing, configuration, errors, and the Rust codec. It
  uses `no_std` with `alloc`, forbids unsafe code, and has zero external
  dependencies.
- `silkr-napi` (`crates/silkr-napi`) calls `silkr-core` for encoding, decoding,
  and duration, and owns the npm package manifest, TypeScript definitions, tests,
  and release scripts. Sync calls read the input view directly. Async calls
  snapshot the input before dispatching to libuv. Each stream owns its codec state.
  Queued cancellation drops the snapshot. Active tasks poll at packet boundaries.
  Production builds of the core and Node addon require no C compiler.
- `silkr-oracle` (`crates/silkr-oracle`, unpublished and excluded from
  `default-members`) compiles the vendored Skype SILK SDK 1.0.9 under
  `crates/silkr-oracle/vendor/silk/` and hosts all differential parity tests
  against `silkr-core`. C FFI and the associated safety invariants belong here.
- `silkr-wasm` is an independent workspace with a per-instance exchange buffer.

## Rust modules

Place arithmetic in `fixed`, ROM in `tables`, and shared DSP in `dsp`. Keep
state with its stage, limit Rust files to about 300 lines, and use private or
`pub(crate)` helpers. Reserve crate-root exports for the codec and container API.
The `resampler` processes caller-supplied PCM and retains the filter delays.

`limits` checks byte and duration budgets. `codec/params` describes frame parameters.
`entropy` owns packet-local arithmetic and maps indices to excitation and LTP.

`lpc` owns LPC analysis and synthesis. Both directions share NLSF codebooks,
LPC interpolation, and pitch contour tables. `encoder` retains rate control,
VAD, prediction, shaping, and quantizer history. The standard and delayed
decision quantizers share rewhitening, gain scaling, and feedback.

`Decoder` processes one borrowed packet at a time with packet-local entropy
state and persistent synthesis, PLC, CNG, high-pass, and resampler history.
It commits history and delivers PCM after the entire packet succeeds. An
empty packet represents one missing frame. `decode_silk` reads both container
headers and emits signed 16-bit little-endian PCM. `inspect_packet` exposes
frame flags and the LBRR payload for caller-directed recovery.

`Encoder` takes one complete packet of mono PCM and owns its codec history.
It supports one to five frames per packet and applies configuration changes
between packets. `encode_silk` writes 20 ms packets, zero-pads the last partial
frame, and represents DTX suppression with zero-length packets. The Node
binding requires at least one complete PCM frame before padding a tail.
`EncodedPacket` carries the DTX frame count to `Writer::write_encoded_packet`.

## Differential tests

Register each native reference bridge in `build_oracle` in `silkr-oracle`'s
`build.rs`. The Rust wrappers validate lengths and buffer shapes before FFI
and document each unsafe block. Use the original C routine to compute the
expected result, with bridge guards for inputs outside its defined domain.

Keep pure-Rust API tests under `crates/silkr-core/tests` and C-SDK differential
tests under `crates/silkr-oracle/tests`. CI checks the core for wasm32 and runs
the standalone WebAssembly adapter in Node.
