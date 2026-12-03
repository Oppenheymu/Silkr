# Rust codec migration

The vendored SDK supplies the production encoder and Node decoder. Limit this checklist to 90 lines.

## Completed

- `framing` handles SILK v3 standard and Tencent headers, little-endian packet
  lengths, framing errors, and duration. The Tencent writer omits the trailer.
- `fixed` ports wrapping and saturating arithmetic, shifts, multiply-accumulates,
  and integer division. Its integration tests compare with the SDK macro oracle.
- `tables` ports the SDK's gain, LTP, pitch-lag, pulse, sign, type-offset, and
  miscellaneous tables, including all four NLSF codebooks, with C oracle parity.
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
- Session 08 ports `NLSF_VQ_weights_laroia`, `NLSF_VQ_sum_error_FIX`,
  `NLSF_VQ_rate_distortion_FIX`, `NLSF_MSVQ_encode_FIX`, `process_NLSFs_FIX`,
  `find_LPC_FIX`, and `VQ_nearest_neighbor_FIX`. Oracle parity covers all four
  rates, survivor limits 2, 4, and 16, and optional interpolation.
- Session 09 ports `pitch_est_tables`, `apply_sine_window`,
  `pitch_analysis_core`, and `find_pitch_lags_FIX`. Oracle parity covers all
  rates and complexities, pitch decisions and history, LPC gain, and residuals.
- Session 10 `encoder/pred` ports `find_LTP_FIX`, `LTP_analysis_filter_FIX`,
  `LTP_scale_ctrl_FIX`, `quant_LTP_gains_FIX`, `find_pred_coefs_FIX`,
  `process_gains_FIX`, `residual_energy_FIX`, and `residual_energy16_FIX`.
  C parity covers both signal types, all LTP codebooks, and three bitrates per
  internal rate at each complexity, including packet history and interpolation.
- Session 11 ports VAD, SWB detection, HP and LP cutoff, and bandwidth control.
  C parity covers VAD history, filter PCM, SWB and WB detection, and both cutoff transitions over 640 frames.
- Session 12 `encoder/shaping` ports `noise_shape_analysis_FIX` and `prefilter_FIX`.
  C parity covers shaping parameters, weighted PCM, and filter history at four rates, three complexities, and three bitrates per rate.
- Sessions 13 and 14 `encoder/nsq` port `NSQ` and `NSQ_del_dec` with shared state.
  Oracle parity covers pulses, PCM, state, and the winning delayed decision seed
  with two and four paths, all internal rates, high and low bitrates, and
  continuous voiced and unvoiced frames with delay, gain, and sample boundaries.
- The unused ARM OABI wrapper `SKP_DIV32_arm` is covered by `fixed::div32`.

## Staged module consumers

| Port | Planned consumers |
| --- | --- |
| `encoder::vad` and `encoder::bandwidth` | 17 frame processing and codec control, 18 API input bandwidth detection |
| `pitch::encode` | 17 frame processing runs the estimator and commits lag history |
| `resampler::Resampler` | 17 encoder codec control, 18 encoder API |
| `entropy` and `codec/state` | 17 encoder frames and LBRR, 18 encoder API |
| `encoder::shaping` and `encoder::nsq` | 17 runs shaping, chooses a quantizer, and codes the delayed decision winner's seed |
| `encoder::pred` and its LPC and LDL dependencies | 17 frame processing runs prediction and gain processing after pitch and noise shaping |
| `lpc::gain` | 17 LBRR gain reconstruction |
| `decoder::lbrr` | 17 encoder frame and packet-size changes |

## Remaining sessions

The C file stems are relative to `vendor/silk/src/SKP_Silk_*.c`.

| Session | Rust modules and scope | SDK C file stems |
| --- | --- | --- |
| 17 | `encoder` frame processing, codec control, and redundancy | `init_encoder_FIX`, `control_codec_FIX`, `encode_frame_FIX` |
| 17 | Node decoder backend switch | Integrate the Rust decoder with the Node entry points |
| 18 | Encoder packet API | `enc_API` |
| 19 | Rust encoder backend integration and parity | Workspace integration for Rust and Node, end-to-end differential verification |
