# Fixed-point porting pitfalls

Keep this list within 60 lines and verify operations against the C source.

- Use `fixed` for wrap, saturation, and masked shifts. Rounded shifts break ties upward.
- `SMULWB` treats the low halfword of its second operand as signed. Full-word
  products use an `i64` intermediate before the prescribed shift and narrowing.
- `abs32` wraps at `i32::MIN`. `div32` takes a nonzero divisor, truncates toward
  zero, and wraps the minimum-word quotient by minus one.
- SDK energy accumulation peels a halfword at addresses congruent to 2 modulo 4.
  Preserve pairing, logical shifts, and headroom. The bridge returns zeros for
  empty input because the SDK alignment prologue can read before checking length.
- Clip the sigmoid before taking the magnitude of `i32::MIN`.
- Carry an unpaired filter-bank sample forward and use disjoint buffers or a tested in-place API.
- The resampler carries filter delays and restarts Q16 phase per batch. Use full 10 or 20 ms chunks
  at standard rates for nominal counts. Down2 drops a trailing sample.
- Fractional IIR/FIR reads six history halfwords. Above 48 kHz, preserve stride holes and reject unwritten reads.
- The range decoder zero-pads four-byte lookahead. Check consumed length and final padding.
- If only LBRR overflows, code Last and omit the suffix. Preserve main payload errors.
  Preserve the SDK's original main length for channel feedback. Reject a missing advertised suffix.
- Pulse blocks allow seven LSB escape layers. Widen signed pulses before taking magnitude.
  Decode shell splits in depth-first order and select the first rate level on ties.
- Preserve the LPC inverse-gain step-down algorithm's approximate reciprocal,
  signed high-word products, and Q24-to-Q16 rounding. Instability leaves a
  partial Q30 gain, and zero Q30 gain can still accompany a stable result.
- NLSF-to-LPC keeps the SDK's `98369` peak cap and rounded Q12 stability
  expansion. LPC-to-NLSF uses the truncating wide expander, searches both
  polynomials within the same cosine interval, and can mutate the Q16 input.
- NLSF beam search keeps the first tie. Add fluctuation costs from stabilized
  and previous quantized NLSFs with saturation. LPC interpolation compares
  energies at a common scale after omitting each subframe's history prefix.
- Shift lagged products before summing, and remove Gram matrix history before the shift floor.
  LDL loads every diagonal and restarts on retry.
- Pitch uses arithmetic shifts at each rate, sizing headroom from the peak
  square and treating a clipped peak as 32768. Stage 1 uses 40-sample windows
  at 4 kHz and sizes headroom for 80 samples. Stage 2 reads convolution marks at
  `lag + 1` for centers and `lag + 2` for correlation windows.
- Stage 3 anchors contours at the clipped start, removes old energy before saturating
  the new term, and shifts each subframe sum by two. The first sine-window recurrence adds one in Q16.
- Carry the full gain index across conditional frames, cap the reconstructed logarithm, and preserve each residual energy's signed Q.
- LTP scales the LDL-loaded matrix and smooths using the correlation shift.
  Update scale history for every voiced frame and use loss thresholds on packet starts.
- VAD carries full last-subframe energy and adds half the current lookahead. SWB filters at most one frame and counts the full input.
- LP tap interpolation averages at half scale and starts from the upper tap above half scale.
- Shaping analysis adds a coding-quality offset to nonzero warping. The
  prefilter uses base warping and reads the two packed LF Q14 taps as signed.
- An unvoiced prefilter frame uses the carried lag, then stores the current last lag.
- Decoder LTP advances only for voiced synthesis. Rewhitening checks span and order.
- Rate changes clear PCM and LPC prefixes and restart resampling. PLC and CNG
  reset on use. PLC skips taps past the allocation after a reset with a short lag.
- NSQ moves the newest PCM and shaping frame into the history prefix. Each gain
  change rescales one frame's worth of Q10 shaping history up to the write index.
- NSQ starts dither from the frame seed and adds each signed pulse after reconstruction.
- Delayed NSQ caps the delay at the active lag minus three. Flush pending PCM
  before midpoint rewhitening and restart commitment without resetting the ring.
- Rescale pending prediction and shaping history. Keep each queued sample's reconstruction gain.
- Penalize paths by the oldest dither seed before replacing a survivor. Path ties keep the
  first index, candidate ties favor the second level, and entropy coding uses the winner's initial seed.
- Resample PCM on encoder bandwidth changes. Keep the active-speech gain average and LTP scale smoothing.
- LBRR codes the previous VAD flag and can change the main quantizer's seed. Suppress DTX output after updating packet history.
