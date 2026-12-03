# Codec architecture

Keep this guide within 60 lines. Track the sequence in [migration-status.md](migration-status.md).

## Crate boundaries

- `silkr-core` owns framing, configuration, errors, and the Rust codec. It
  uses `no_std` with `alloc`, forbids unsafe code, and has no native dependency.
- `silkr-sys` builds the vendored Skype SILK SDK 1.0.9 fixed-point C sources.
  The `engine` feature supplies the production codec. The `oracle` feature
  exposes C reference calls. C FFI and the associated safety invariants belong here.
- `silkr-napi` binds the Rust configuration and framing types and calls the engine.
  Synchronous and asynchronous Node entry points own per-call codec state.

## Rust modules

Place arithmetic in `fixed`, ROM in `tables`, and shared DSP in `dsp`. Keep
state with its stage, limit Rust files to about 300 lines, and use private or
`pub(crate)` helpers. Reserve crate-root exports for the codec and container API.
The `resampler` processes caller-supplied PCM and retains the filter delays.

`codec/define` centralizes limits and `codec/state` describes frame parameters.
`entropy` owns packet-local arithmetic and maps indices to excitation and LTP.

`lpc` owns Burg and Schur analysis, reflection conversion, and synthesis with
caller-owned Q14 history. Both codec directions share NLSF codebooks and interpolation.
`dsp` owns correlations and LDL. Pitch search shares contour ROM with reconstruction.
`encoder/vad` retains band energy and noise history. `encoder/bandwidth` owns filter and rate state.
`encoder/shaping` derives Q13 AR taps and gains from VAD and pitch controls. Its
prefilter carries warped LPC, harmonic, and low-frequency history into the next frame.
`encoder/pred` takes the pitch residual and lags, PCM history, and shaping gains.
It returns quantized LTP and LPC controls, scaled residual energies, and processed
gains. The caller retains NLSF, LTP scale, and gain index history across frames.
`encoder/nsq` shares persistent history, rewhitening, gain scaling, and feedback
between the standard and stack-based delayed decision quantizers.

`Decoder` processes one borrowed packet at a time with packet-local entropy
state and persistent synthesis, PLC, CNG, high-pass, and resampler history.
It commits history and delivers PCM after the entire packet succeeds. An
empty packet represents one missing frame. `decode_silk` reads both container
headers and emits signed 16-bit little-endian PCM. `inspect_packet` exposes
frame flags and the LBRR payload for caller-directed recovery.

`Encoder` takes one complete packet of mono PCM and owns its codec history.
It supports one to five frames per packet and applies configuration changes
between packets. `encode_silk` writes 20 ms packets, zero-pads the last partial
frame, and represents DTX suppression with zero-length packets.

## Differential tests

Register each native reference bridge in the `oracle` branch of `silkr-sys`'s
`build.rs`. The Rust wrappers validate lengths and buffer shapes before FFI
and document each unsafe block. Use the original C routine to compute the
expected result, with bridge guards for inputs outside its defined domain.

Keep parity tests under `silkr-core/tests`. DSP tests import private stages by
path and compare fixed-seed and boundary inputs. `decoder_e2e` uses SDK-encoded
audio, including packet flags, LBRR, malformed input, and rate changes.
`encoder_e2e` compares Rust payload bytes against the SDK's public encoder API.
The core-only WebAssembly check exercises the graph without the native reference.
