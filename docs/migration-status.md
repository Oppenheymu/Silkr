# Rust codec migration

The pure-Rust codec is being built incrementally. The vendored SDK remains the
production encoder and decoder. Keep this checklist current within 90 lines.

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
- `SKP_Silk_div_oabi.c` is N/A. It only defines the legacy ARM OABI signed
  division wrapper `SKP_DIV32_arm`, with no callers in this SDK tree. Rust uses
  `fixed::div32` for signed division by a nonzero divisor.

## DSP consumers

The DSP module remains crate-private while production callers are staged.
These are the first planned consumers and places to check the dead-code
expectation when wiring them in.

| Port | Planned consumers |
| --- | --- |
| `math` | 08 pitch analysis, 09 LTP gain, 10 VAD and cutoff filters, 12 gain quantization |
| `vector` | 04 correlation, 05 LPC, 08 pitch normalization, 09 predictor scaling |
| `sort` | 06 NLSF stabilization, 07 NLSF codebook search, 08 pitch candidate selection |
| `filter` | 08 pitch prediction error, 09 LPC residual, 10 VAD and cutoff filters, 15 decoder output |

## Remaining sessions

The C file column uses stems relative to `vendor/silk/src/SKP_Silk_*.c`.
Rows list the files owned by each session and flag header-only or integration work.

| Session | Rust modules and scope | SDK C file stems |
| --- | --- | --- |
| 02 | `codec/define`, `codec/state`, and shared fixed-point inlines | Header work in `SKP_Silk_define.h`, `SKP_Silk_structs.h`, `SKP_Silk_structs_FIX.h`, and `SKP_Silk_Inlines.h` |
| 03 | `resampler` dispatch, state, kernels, and coefficient ROM | `resampler`, `resampler_rom`, `resampler_up2`, `resampler_down2`, `resampler_down2_3`, `resampler_down3`, `resampler_private_AR2`, `resampler_private_ARMA4`, `resampler_private_copy`, `resampler_private_down4`, `resampler_private_down_FIR`, `resampler_private_IIR_FIR`, `resampler_private_up2_HQ`, `resampler_private_up4` |
| 04 | `dsp/correlation`, `dsp/linear_solver` | `autocorr`, `warped_autocorrelation_FIX`, `corrMatrix_FIX`, `regularize_correlations_FIX`, `solve_LS_FIX` |
| 05 | `lpc` analysis, synthesis, and stability | `burg_modified`, `schur`, `schur64`, `k2a`, `k2a_Q16`, `LPC_inv_pred_gain`, `LPC_synthesis_filter`, `LPC_synthesis_order16`, `bwexpander`, `bwexpander_32` |
| 06 | `nlsf` conversion, stabilization, and interpolation | `A2NLSF`, `NLSF2A`, `NLSF2A_stable`, `NLSF_stabilize`, `LSF_cos_table`, `interpolate` |
| 07 | `nlsf/quantizer` and codebook search | `NLSF_MSVQ_encode_FIX`, `NLSF_MSVQ_decode`, `NLSF_VQ_weights_laroia`, `NLSF_VQ_sum_error_FIX`, `NLSF_VQ_rate_distortion_FIX`, `process_NLSFs_FIX`, `VQ_nearest_neighbor_FIX` |
| 08 | `pitch` estimation and lag reconstruction | `pitch_analysis_core`, `pitch_est_tables`, `find_pitch_lags_FIX`, `apply_sine_window`, `decode_pitch` |
| 09 | `predictor` LTP, spectral prediction, and residual energy | `find_LTP_FIX`, `find_LPC_FIX`, `find_pred_coefs_FIX`, `LTP_analysis_filter_FIX`, `LTP_scale_ctrl_FIX`, `quant_LTP_gains_FIX`, `residual_energy_FIX`, `residual_energy16_FIX` |
| 10 | `front_end` VAD, cutoff filters, and bandwidth detection | `VAD`, `detect_SWB_input`, `HP_variable_cutoff_FIX`, `LP_variable_cutoff`, `control_audio_bandwidth` |
| 11 | `entropy/range` arithmetic coder | `range_coder` |
| 12 | `entropy/pulses` and parameter coding | `shell_coder`, `code_signs`, `encode_pulses`, `decode_pulses`, `encode_parameters`, `decode_parameters`, `gain_quant` |
| 13 | `encoder/shaping` prefilter, gain control, and noise shaping | `prefilter_FIX`, `process_gains_FIX`, `noise_shape_analysis_FIX` |
| 14 | `encoder/nsq` noise shaping quantizers | `NSQ`, `NSQ_del_dec` |
| 15 | `decoder` synthesis, frame processing, and configuration | `decode_core`, `decode_frame`, `decoder_set_fs`, `create_init_destroy` |
| 16 | `decoder/plc`, `decoder/cng`, and loss recovery | `PLC`, `CNG` |
| 17 | `encoder` frame processing, codec control, and redundancy | `init_encoder_FIX`, `control_codec_FIX`, `encode_frame_FIX`, `LBRR_reset` |
| 18 | `codec` packet, encoder, and decoder entry points | `enc_API`, `dec_API` |
| 19 | Rust backend integration and codec parity | Workspace integration for Rust and Node, end-to-end differential verification |
