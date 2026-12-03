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

Place arithmetic in `fixed`, ROM in `tables`, and shared DSP in `dsp`. Keep
state with its stage, limit Rust files to about 300 lines, and use private or
`pub(crate)` helpers. Reserve crate-root exports for the codec and container API.
The `resampler` processes caller-supplied PCM and retains the filter delays.

`codec/define` centralizes shared codec limits. `codec/state` describes the
quantized frame parameters and decoded metadata. `entropy` owns per-packet
arithmetic state and returns quantized indices and excitation to the codec.
It maps LTP vectors and scaling from the existing tables. Decoder synthesis
owns reconstruction and state carried between packets.

`lpc` owns Burg and Schur analysis, reflection conversion, both directions of
LPC and NLSF conversion, and synthesis with caller-owned Q14 history.
Encoder LPC analysis selects interpolation by residual energy and shares NLSF
codebook selection, stabilization, and interpolation with decoding.
`dsp` owns autocorrelation, lagged correlation matrices, and the LDL solver.
Pitch search shares contour ROM with reconstruction and updates LTP correlation.
`encoder/vad` retains band energy and noise history. `encoder/bandwidth` retains
filter, detector, and bitrate history. Codec control applies rate changes and resets LP.
`encoder/pred` takes the pitch residual and lags, PCM history, and shaping gains.
It returns quantized LTP and LPC controls, scaled residual energies, and processed
gains. The caller retains NLSF, LTP scale, and gain index history across frames.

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

Keep parity tests under `silkr-core/tests`. DSP tests import private stages by
path and compare fixed-seed and boundary inputs. `decoder_e2e` uses SDK-encoded
audio, including packet flags, LBRR, malformed input, and rate changes.
The core-only WebAssembly check exercises the graph without the native reference.
