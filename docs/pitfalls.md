# Fixed-point porting pitfalls

Keep this list within 60 lines and verify operations against the C source.

- Use `fixed` for wrapping and signed multiply-accumulate operations. Narrowing
  discards upper bits. Saturate where the SDK saturates.
- Distinguish logical and arithmetic right shifts. SDK rounded shifts break
  ties toward positive infinity. The Rust plain shifts mask their counts
  and the rounded helpers define zero, full-width, and larger counts.
- `SMULWB` treats the low halfword of its second operand as signed. Full-word
  products use an `i64` intermediate before the prescribed shift and narrowing.
- `abs32` wraps at `i32::MIN`. `div32` takes a nonzero divisor, truncates toward
  zero, and wraps the minimum-word quotient by minus one.
- SDK energy accumulation peels a halfword at addresses congruent to 2 modulo 4.
  Preserve pairing, logical shifts, and headroom. The bridge returns zeros for
  empty input because the SDK alignment prologue can read before checking length.
- The sigmoid saturates before taking the magnitude of `i32::MIN`. The C
  bridge supplies the negative clipping threshold for that boundary.
- The analysis filter bank processes complete pairs. Streaming callers carry a
  trailing sample forward themselves when a chunk ends between pair members.
- C callers can reuse input for biquad or analysis filter bank output. Use
  disjoint buffers or an in-place entry point with state and output parity tests.
- The resampler carries filter delays across calls and restarts its Q16 phase
  for each batch. At standard SILK rates, use full 10 or 20 ms chunks for
  the nominal sample count. A trailing sample in a down2 stage is discarded.
- The fractional IIR/FIR interpolator reads six 16-bit history samples.
  The SDK copies additional bytes through its word array.
- Above 48 kHz, the SDK advances the output pointer by a rounded Q16 stride.
  A short chunk can leave an unwritten slot or request post-upsample input
  the inner kernel did not produce. Preserve caller buffer contents in
  unwritten slots and reject a batch that would read unwritten scratch data.
- The range decoder zero-pads four-byte lookahead. Check consumed length and
  final padding at the SDK boundaries. An LBRR terminator requires a suffix.
  The SDK encoder can omit the suffix when its output buffer is too small.
  SILK has no checksum, so a byte flip can still produce a valid packet.
- A pulse block can signal up to seven LSB escape layers. Widen signed 8-bit
  pulses before taking magnitude. Decode shell splits in depth-first order
  and select the first rate level on ties.
- Preserve the LPC inverse-gain step-down algorithm's approximate reciprocal,
  signed high-word products, and Q24-to-Q16 rounding. Instability leaves a
  partial Q30 gain, and zero Q30 gain can still accompany a stable result.
- NLSF-to-LPC keeps the SDK's `98369` peak cap and rounded Q12 stability
  expansion. LPC-to-NLSF uses the truncating wide expander, searches both
  polynomials within the same cosine interval, and can mutate the Q16 input.
- NLSF beam search keeps the first path on ties. Fluctuation costs compare
  stabilized candidates with the previous quantized NLSF and saturate when
  added to the last stage cost. LPC interpolation compares energies at a
  common scale after omitting each subframe's history prefix.
- Lagged correlations shift each sample product before accumulation. The Gram
  matrix removes history before applying the requested shift floor. LDL adds
  its retry load to every diagonal and restarts factorization.
- Decode subframe gains with the packet's absolute or delta index mode. The
  SDK caps the logarithm used for gain reconstruction and carries the full
  accumulated index forward across conditional frames.
- Only voiced subframes advance the decoder's LTP position. Rewhitening checks
  the lag against the LTP span and LPC order.
- Rate changes clear the maximum-frame PCM prefix and LPC delay prefix and
  restart output resampling. PLC and CNG reset rate-dependent state on use.
- After reset, PLC skips taps beyond the LTP allocation when the lag is smaller
  than half the tap count. The oracle rejects that SDK case.
