# Fixed-point porting pitfalls

Keep this list within 60 lines and verify operations against the C source.

- Use `fixed` for wrapping, signed multiply-accumulate, and SDK saturation.
- SDK rounded shifts break ties toward positive infinity. Plain shifts mask
  counts. Rounded helpers define zero, full-width, and larger counts.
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
- The fractional IIR/FIR reads six 16-bit history samples from a larger SDK copy.
- Above 48 kHz, the rounded Q16 stride can leave output holes or overread
  short batches. Preserve unwritten slots and reject reads of unwritten scratch.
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
- NLSF beam search keeps the first tie. Add fluctuation costs from stabilized
  and previous quantized NLSFs with saturation. LPC interpolation compares
  energies at a common scale after omitting each subframe's history prefix.
- Lagged correlations shift each sample product before accumulation. The Gram
  matrix removes history before applying the requested shift floor. LDL adds
  its retry load to every diagonal and restarts factorization.
- Pitch uses arithmetic shifts at each rate, sizing headroom from the peak
  square and treating a clipped peak as 32768. Stage 1 uses 40-sample windows
  at 4 kHz and sizes headroom for 80 samples. Stage 2 reads convolution marks at
  `lag + 1` for centers and `lag + 2` for correlation windows.
- Stage 3 anchors contour offsets at the clipped search start, removes old
  energy before saturating the new term, and shifts each subframe sum by two
  before combining. The first sine-window recurrence adds one in Q16.
- Carry the full gain index across conditional frames. The gain reconstructor
  caps its logarithm. Gain limiting keeps each residual energy's signed Q.
- LTP scales the LDL-loaded matrix and smooths using the correlation shift.
  Update scale history for every voiced frame and use loss thresholds on packet starts.
- Only voiced subframes advance the LTP position. Rewhitening checks span and order.
- Rate changes clear PCM and LPC history prefixes and restart output resampling.
  PLC and CNG reset on use. After reset, PLC skips taps past the LTP allocation
  when the lag is smaller than half the tap count.
