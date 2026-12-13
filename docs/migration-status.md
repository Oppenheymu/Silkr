# Rust codec migration

Limit this checklist to 90 lines.

## Completed (100% pure Rust codec)

- `framing` handles both headers, packet lengths, framing errors, duration, and Tencent trailer omission.
- `fixed` ports arithmetic, shifts, multiply-accumulates, and division with SDK macro parity.
- `tables` ports SDK ROM, including all four NLSF codebooks, with C oracle parity.
- Session 01 `dsp` ports `lin2log`, `log2lin`, `sigm_Q15`, `sum_sqr_shift`,
  `inner_prod_aligned`, `array_maxabs`, `scale_copy_vector16`, `scale_vector`,
  `sort`, `biquad`, `biquad_alt`, `MA`, and `ana_filt_bank_1` with filter-state parity.
- Session 02 `resampler` ports all 14 SDK resampler sources and state across
  49 common rate pairs, extended rates, short chunks, resets, and standalone decimators.
- Session 03 `entropy` ports the range coder, shell coder, excitation signs,
  pulses, and frame parameter coding; `codec/define` and `codec/state` share limits and types.
- Session 04 ports `LSF_cos_table`, `NLSF_MSVQ_decode`, `NLSF_stabilize`,
  `NLSF2A`, `NLSF2A_stable`, `LPC_inv_pred_gain`, `LPC_synthesis_filter`,
  `LPC_synthesis_order16`, `bwexpander`, `bwexpander_32`, `interpolate`,
  `decode_pitch`, and `gain_quant` across both LPC orders and stability retries.
- Session 05 ports `decoder_set_fs`, `decode_core`, `PLC`, `CNG`, and `LBRR_reset`
  with voiced/unvoiced history, consecutive loss fades, comfort noise, and rate switches.
- Session 06 completes **Milestone 1 (Pure-Rust Decoder)** with `decode_frame`
  and `dec_API` (init, packet inspection, LBRR extraction, PLC, and output resampling)
  verified across all four internal rates, seven output rates, both headers, and 1-5 frames/packet.
- Session 07 ports `autocorr`, `warped_autocorrelation_FIX`, `corrMatrix_FIX`,
  `regularize_correlations_FIX`, `solve_LS_FIX`, `schur`, `schur64`, `k2a`,
  `k2a_Q16`, `burg_modified`, and `A2NLSF` with bandwidth expansion and fallback parity.
- Session 08 ports `NLSF_VQ_weights_laroia`, `NLSF_VQ_sum_error_FIX`,
  `NLSF_VQ_rate_distortion_FIX`, `NLSF_MSVQ_encode_FIX`, `process_NLSFs_FIX`,
  `find_LPC_FIX`, and `VQ_nearest_neighbor_FIX` across all rates and survivor limits.
- Session 09 ports `pitch_est_tables`, `apply_sine_window`, `pitch_analysis_core`,
  and `find_pitch_lags_FIX` across all rates and complexities.
- Session 10 `encoder/pred` ports `find_LTP_FIX`, `LTP_analysis_filter_FIX`,
  `LTP_scale_ctrl_FIX`, `quant_LTP_gains_FIX`, `find_pred_coefs_FIX`,
  `process_gains_FIX`, `residual_energy_FIX`, and `residual_energy16_FIX`.
- Session 11 ports VAD, SWB detection, HP/LP cutoff, and bandwidth control across 640-frame transitions.
- Session 12 `encoder/shaping` ports `noise_shape_analysis_FIX` and `prefilter_FIX`.
- Sessions 13-14 `encoder/nsq` port `NSQ` and `NSQ_del_dec` with shared state,
  2- and 4-path delayed decisions, winning seed parity, and continuous frame history.
- Session 15 ports `control_codec_FIX`, `init_encoder_FIX`, `encode_frame_FIX`,
  and `enc_API`, assembling the full packet encoder across 1-5 frames/packet, DTX,
  LBRR, padded tails, and mid-stream reconfiguration.
- Session 16 completes **Milestone 2 (Pure-Rust Encoder)**. All 110 SDK C sources
  are accounted for (`fixed::div32` covers ARM OABI division; unused SDK macros/ROM omitted).
  The original 2,304 cases compared encoded packets and container bytes across six input rates,
  four packet sizes, four bit rates, three complexities, four DTX/FEC settings and two headers.
  Separate tests covered PCM and duration on a smaller set.
- Session 17 cuts Node encoding, decoding, and duration over to `silkr-core`.
  `silkr-sys` compiles the SDK only for oracle tests; Node retains its 20 ms minimum PCM check.
- Session 18 completes final hardening and audit: Rust (`tests/robustness.rs`) and Node
  (`tests/codec.test.ts`) stress suites cover fuzzed streams, oversized/zero-length packets,
  all rate/bitrate/amplitude boundaries, and concurrent threads/`Promise.all`. Workspace,
  `wasm32-unknown-unknown`, npm packaging scripts, `README.md`, `NOTICE`, and docs are audited.

## Differential and robustness checks

Run `cargo test -q --locked -p silkr-oracle --test encoder_e2e -- --nocapture` to print
coverage by packet size. The matrix exercises 2,520 encoder configurations across seven
input rates (including 32 kHz), one to five frames per packet, 5/12/24/48/64/100 kbps,
three complexities and all four DTX/FEC settings. Both headers give 5,040 container,
duration and PCM comparisons. Each stream checks raw SDK payloads and legacy framing.
The timed writer expands a suppressed packet into one missing packet per frame. The
reference decoder makes one PLC call per missing frame. Rust inspection, duration and
decoded length are checked against the original PCM timeline independently of SDK parity.
The matrix uses lower-amplitude noise at 100 kbps. Separate capacity tests verify that
overloading the main range coder returns codec status `-9`.

### LBRR capacity exception

In `SKP_Silk_encode_frame_FIX.c` the SDK writes the LBRR termination symbol before
checking whether the suffix fits. At 24 kHz, 64 kbps, high complexity, 20% packet
loss and five frames per packet, the deterministic half-scale noise regression produces
six SDK packets. Packets two through six advertise a missing suffix. The SDK parameter
decoder returns `-5` and Rust reports `CorruptPacket`. The test preserves those SDK
outputs for comparison and checks the rejected termination symbol with a one-byte probe.

Rust now predicts the final arithmetic length before committing the symbol, avoiding a
rollback across carry propagation. It omits only the oversized suffix and writes the
ordinary final symbol. The original main length still drives channel feedback. This
keeps the main audio available and avoids changing future encoder decisions. In the
boundary regression a 564-byte suffix is preserved byte for byte at totals of 1,023
and 1,024 bytes, and omitted at 1,025. Both decoders accept the repaired output.
When the original main payload alone exceeds the limit, the encoder preserves
the SDK capacity error even if a shorter termination symbol would fit.

### Reproducible randomized runs

The default `robustness` suite exercises seeded PCM streams, bit flips, truncations,
and arbitrary payloads. Run the extended version separately with
`cargo test -q --release --locked -p silkr-core --test robustness randomized_soak -- --ignored --nocapture`.
Set `SILKR_SOAK_SEED` to a decimal u64 and `SILKR_SOAK_CASES` to a positive count
(default 10,000). To replay a failure, use its printed case seed and a count of one.
All matrix and randomized inputs are synthetic.

## Five-minute Node benchmark

`npm run benchmark` uses 24 kHz synthetic mono PCM, Tencent framing, complexity 2, and DTX off.
Three-run release medians on Windows x64, Core i7-12700K (affinity `0xF`), Node 24.16.0, Rust 1.99.0. C baseline `b56bf88`.

| Target | C encode | Rust encode | C decode | Rust decode |
| --- | ---: | ---: | ---: | ---: |
| 24 kbps | 2511.8 ms | 1832.8 ms | 189.4 ms | 166.7 ms |
| 48 kbps | 3396.9 ms | 2538.5 ms | 209.5 ms | 196.8 ms |
| 64 kbps | 3425.5 ms | 2558.4 ms | 209.1 ms | 202.1 ms |

Encoded SILK and decoded PCM matched byte for byte at each target rate.
