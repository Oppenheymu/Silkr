# Rust codec migration

The Rust decoder is available in `silkr-core`. The vendored SDK supplies the
encoder and the Node decoder backend. Keep this checklist within 90 lines.

## Completed

- `framing` handles SILK v3 standard and Tencent headers, little-endian packet
  lengths, framing errors, and duration. The Tencent writer omits the trailer.
- `fixed` ports wrapping and saturating arithmetic, shifts, multiply-accumulates,
  and integer division. Its integration tests compare with the SDK macro oracle.
- `tables` ports the SDK's gain, LTP, pitch-lag, pulse, sign, type-offset, and
  miscellaneous tables, including all four NLSF codebooks. The table oracle
  compares the Rust values with the linked SDK data.
- Session 01 `dsp` adds `lin2log`, `log2lin`, `sigm_Q15`, `sum_sqr_shift`,
  `inner_prod_aligned`, `array_maxabs`, `scale_copy_vector16`, `scale_vector`,
  `sort`, `biquad`, `biquad_alt`, `MA`, and `ana_filt_bank_1`.
  The integration suite compares all entry points, including filter state.
- Session 02 `resampler` ports the SDK's 14 resampler sources and state.
  The C oracle checks continuous 20 ms PCM at all 49 common rate pairs,
  extended rates, short chunks, filter reset, and standalone decimator state.
- Session 03 `entropy` ports the range coder, shell coder, excitation signs,
  pulses, and the arithmetic portion of frame parameter coding. `codec/define`
  and `codec/state` share the limits and parameter types. The C oracle checks
  all four internal bandwidths, voiced and unvoiced frames, conditional packet
  state, LBRR, and malformed input. Packets from SDK-encoded PCM re-encode
  byte for byte from the Rust-decoded indices.
- Session 04 ports `LSF_cos_table`, `NLSF_MSVQ_decode`, `NLSF_stabilize`,
  `NLSF2A`, `NLSF2A_stable`, `LPC_inv_pred_gain`, `LPC_synthesis_filter`,
  `LPC_synthesis_order16`, `bwexpander`, `bwexpander_32`, `interpolate`,
  `decode_pitch`, and both directions of `gain_quant`. C parity covers both
  LPC orders, coefficient limiting, stability retries, PCM and synthesis state,
  all transmitted pitch indices, and gain history across frames.
- Session 05 ports `decoder_set_fs`, `decode_core`, `PLC`, `CNG`, and
  `LBRR_reset`. The oracle checks PCM and carried state for voiced and unvoiced
  frames, consecutive losses, recovery fades, comfort noise, and all internal
  rate transitions. It also checks that LBRR reset preserves the stored payload.
- Session 06 completes **Milestone 1 (Pure-Rust Decoder)** with `decode_frame`
  and `dec_API`, including initialization, packet inspection, LBRR extraction,
  loss concealment, and output resampling. The frame and SDK API oracles verify
  PCM from real SDK-encoded streams across all four internal and seven output
  rates, both headers, and one to five frames per packet.
- Session 07 ports `autocorr`, `warped_autocorrelation_FIX`, `corrMatrix_FIX`
  (matrix and vector), `regularize_correlations_FIX`, `solve_LS_FIX`, `schur`,
  `schur64`, `k2a`, `k2a_Q16`, `burg_modified`, and `A2NLSF`.
  Oracle parity includes scale and matrix updates, residual Q values, A2NLSF
  bandwidth expansion and fallback, and LPC orders 10 and 16.
- `SKP_Silk_div_oabi.c` is N/A. It only defines the legacy ARM OABI signed
  division wrapper `SKP_DIV32_arm`, with no callers in this SDK tree. Rust uses
  `fixed::div32` for signed division by a nonzero divisor.

## Staged module consumers

These modules remain crate-private while production callers are staged.
Check the dead-code expectations when wiring in their first consumers.

| Port | Planned consumers |
| --- | --- |
| `math`, `vector` | 08 pitch analysis, 09 predictor analysis, 10 VAD and cutoff filters |
| `sort` | 08 pitch candidate selection, 09 NLSF codebook search |
| `filter` | 08 pitch prediction error, 09 LPC residual, 10 VAD and cutoff filters |
| `resampler::down` standalone decimators | 08 pitch analysis |
| `resampler::Resampler` | 17 encoder codec control, 18 encoder API |
| `entropy` and `codec/state` | 17 encoder frames and LBRR, 18 encoder API |
| `lpc::bandwidth`, `lpc::pred_gain` | 08 pitch analysis, 09 LPC prediction, 13 noise shaping |
| `dsp::correlation`, `dsp::linear_solver` | 08 pitch autocorrelation, 09 LTP correlation and LDL, 13 warped autocorrelation |
| `lpc::burg`, `lpc::a2nlsf` | 09 predictor analysis and NLSF interpolation |
| `lpc::reflection` | 08 pitch Q15 Schur and step-up, 13 shaping Q16 Schur and step-up |
| `lpc::nlsf` | 09 NLSF codebook search and prediction |
| `lpc::gain` | 13 encoder gain processing, 17 LBRR gain reconstruction |
| `tables::pitch_contour` | 08 pitch estimation |
| `decoder::lbrr` | 17 encoder frame and packet-size changes |

## Remaining sessions

The C file column uses stems relative to `vendor/silk/src/SKP_Silk_*.c`.
Rows list the files owned by each session and flag header-only or integration work.

| Session | Rust modules and scope | SDK C file stems |
| --- | --- | --- |
| 08 | `pitch` estimation | `pitch_analysis_core`, `pitch_est_tables` search ranges and sizes, `find_pitch_lags_FIX`, `apply_sine_window` |
| 09 | `predictor` LTP, spectral prediction, and residual energy | `find_LTP_FIX`, `find_LPC_FIX`, `find_pred_coefs_FIX`, `LTP_analysis_filter_FIX`, `LTP_scale_ctrl_FIX`, `quant_LTP_gains_FIX`, `residual_energy_FIX`, `residual_energy16_FIX` |
| Before 09 predictor integration | NLSF quantization and codebook search | `NLSF_MSVQ_encode_FIX`, `NLSF_VQ_weights_laroia`, `NLSF_VQ_sum_error_FIX`, `NLSF_VQ_rate_distortion_FIX`, `process_NLSFs_FIX`, `VQ_nearest_neighbor_FIX` |
| 10 | `front_end` VAD, cutoff filters, and bandwidth detection | `VAD`, `detect_SWB_input`, `HP_variable_cutoff_FIX`, `LP_variable_cutoff`, `control_audio_bandwidth` |
| 13 | `encoder/shaping` prefilter, gain control, and noise shaping | `prefilter_FIX`, `process_gains_FIX`, `noise_shape_analysis_FIX` |
| 14 | `encoder/nsq` noise shaping quantizers | `NSQ`, `NSQ_del_dec` |
| 17 | `encoder` frame processing, codec control, and redundancy | `init_encoder_FIX`, `control_codec_FIX`, `encode_frame_FIX` |
| 17 | Node decoder backend switch | Integrate the Rust decoder with the Node entry points |
| 18 | Encoder packet API | `enc_API` |
| 19 | Rust encoder backend integration and parity | Workspace integration for Rust and Node, end-to-end differential verification |
