# Codec architecture

Keep this guide within 60 lines. Track the sequence in [migration-status.md](migration-status.md).

## Crate boundaries

- `silkr-core` owns framing, configuration, errors, and the Rust codec. It
  uses `no_std` with `alloc`, forbids unsafe code, and has no native dependency.
- `silkr-sys` is an internal test crate. Its `oracle` feature compiles the
  vendored Skype SILK SDK 1.0.9 and exposes reference calls for differential
  tests. C FFI and the associated safety invariants belong here.
- `silkr-napi` calls `silkr-core` for encoding, decoding, and duration. Sync
  calls read the input view directly. Async calls snapshot the input before
  dispatching to libuv. Each call owns its codec state. Production builds of
  the core and Node addon require no C compiler.

## Rust modules

Place arithmetic in `fixed`, ROM in `tables`, and shared DSP in `dsp`. Keep
state with its stage, limit Rust files to about 300 lines, and use private or
`pub(crate)` helpers. Reserve crate-root exports for the codec and container API.
The `resampler` processes caller-supplied PCM and retains the filter delays.

`codec/define` centralizes limits and `codec/state` describes frame parameters.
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

## Differential tests

Register each native reference bridge in `build_oracle` in `silkr-sys`'s
`build.rs`. The Rust wrappers validate lengths and buffer shapes before FFI
and document each unsafe block. Use the original C routine to compute the
expected result, with bridge guards for inputs outside its defined domain.

Keep parity tests under `silkr-core/tests`. Tests in `tests/internal` use the
compiled crate's private stages with fixed seeds and boundary inputs. The
end-to-end suites use public APIs to verify bit-exact parity with the SDK,
while `codec.rs` and `robustness.rs` stress the pure Rust API with fuzzed
streams, boundary options, and concurrency. The WebAssembly check builds
`silkr-core` without native dependencies.
