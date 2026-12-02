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

Place arithmetic in `fixed`, ROM in `tables`, and shared processing in `dsp`.
Keep stage state in its owning module. Aim for fewer than 300 lines per Rust
file. Use module-private helpers or `pub(crate)` for cross-module callers.
Reserve crate-root exports for the public codec and container API.

The `resampler` owns filter delays and processes caller-supplied PCM buffers.

`codec/define` centralizes shared codec limits. `codec/state` describes the
quantized frame parameters and decoded metadata. `entropy` owns per-packet
arithmetic state and returns quantized indices and excitation to the codec.
It maps LTP vectors and scaling from the existing tables. Decoder synthesis
owns reconstruction and state carried between packets.

`lpc` owns Burg and Schur analysis, reflection conversion, both directions of
LPC and NLSF conversion, and synthesis with caller-owned Q14 history.
Encoder LPC analysis selects interpolation by residual energy. NLSF
quantization shares codebooks, stabilization, and interpolation with decoding.
`dsp` owns autocorrelation, lagged correlation matrices, and the LDL solver.
Pitch search and reconstruction share contour ROM in `tables`. The encoder
applies the LPC window, filters the residual, and searches at 4 kHz, 8 kHz, and the input rate.
The pitch step updates LTP correlation. The frame encoder commits the last lag.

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
