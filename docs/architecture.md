# Codec architecture

Keep this guide within 60 lines and record the active migration sequence in
[migration-status.md](migration-status.md).

## Crate boundaries

- `silkr-core` owns framing, configuration, errors, and the Rust decoder. It
  uses `no_std` with `alloc`, forbids unsafe code, and has no native dependency.
- `silkr-sys` builds the vendored Skype SILK SDK 1.0.9 fixed-point C sources.
  The `engine` feature supplies the production codec. The `oracle` feature
  exposes C reference calls for differential tests. C FFI and the associated
  safety invariants belong here.
- `silkr-napi` binds the Rust configuration and framing types and calls the
  engine. It provides synchronous and asynchronous Node entry points with
  per-call codec state.

## Rust modules

Place arithmetic in `fixed`, ROM data in `tables`, and shared signal processing
in `dsp`. Keep stateful stages and their state in the codec modules that own
them. Separate modules by algorithm or responsibility, aiming for fewer than
300 lines per Rust source file. Keep helpers module-private and use
`pub(crate)` when callers in other modules need access. Reserve crate-root
exports for the public codec and container API.

The crate-private `resampler` owns the filter delays and processes successive
chunks in caller-supplied PCM buffers.

`codec/define` centralizes shared codec limits. `codec/state` describes the
quantized frame parameters and decoded metadata. `entropy` owns per-packet
arithmetic state and returns quantized indices and excitation to the codec.
It maps LTP vectors and scaling from the existing tables. Decoder synthesis
owns reconstruction and state carried between packets.

`lpc` reconstructs and stabilizes NLSFs, converts them to LPC coefficients,
checks inverse prediction gain, and filters excitation. Its gain quantizer
updates the caller's previous index, and synthesis updates a caller-owned Q14
delay line. `pitch` reconstructs lag contours at the four internal rates.
The cosine and contour ROM lives in `tables`.

`Decoder` processes one borrowed packet at a time with packet-local entropy
state and persistent synthesis, PLC, CNG, high-pass, and resampler history.
It commits history and delivers PCM after the entire packet succeeds. An
empty packet represents one missing frame. `decode_silk` reads both container
headers and emits signed 16-bit little-endian PCM. `inspect_packet` exposes
frame flags and the LBRR payload for caller-directed recovery.

## Differential tests

Register each native reference bridge in the `oracle` branch of `silkr-sys`'s
`build.rs`. The Rust wrappers validate lengths and buffer shapes before FFI
and document each unsafe block. Use the original C routine to compute the
expected result, with bridge guards for inputs outside its defined domain.

Keep parity tests under `silkr-core/tests`. DSP tests compare private stages
by path with fixed-seed inputs and boundary cases. `decoder_e2e` compares the
public decoder with SDK frame and packet decoding of real SDK-encoded audio,
including packet flags, LBRR bytes, malformed input, and rate changes. The
core-only WebAssembly check exercises the graph without the native reference.
