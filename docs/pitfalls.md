# Fixed-point porting pitfalls

Keep this list within 60 lines and verify operations against the C source.

- Use `fixed` for word wrapping and signed multiply-accumulate operations. Casts
  to narrower integer types discard upper bits. Use explicit saturation only
  where the SDK saturates.
- Distinguish logical and arithmetic right shifts. SDK rounded shifts break
  ties toward positive infinity. The Rust plain shifts mask their counts
  and the rounded helpers define zero, full-width, and larger counts.
- `SMULWB` treats the low halfword of its second operand as signed. Full-word
  products use an `i64` intermediate before the prescribed shift and narrowing.
- `abs32` wraps at `i32::MIN`. `div32` takes a nonzero divisor, truncates toward
  zero, and wraps the minimum-word quotient by minus one.
- SDK energy accumulation peels a halfword at addresses congruent to 2 modulo
  4. Match the pairing and preserve the logical shifts and headroom step. The
  Oracle bridge returns zero energy and shift for empty input because the
  vendor's alignment prologue can read before checking the length.
- The sigmoid saturates before taking the magnitude of `i32::MIN`. The C
  bridge supplies the negative clipping threshold for that boundary.
- The analysis filter bank processes complete pairs. Streaming callers carry a
  trailing sample forward themselves when a chunk ends between pair members.
- Some C callers reuse the input buffer for a biquad output or the low band of
  the analysis filter bank. When porting those callers, use disjoint buffers
  or add an explicit in-place entry point with state and output parity tests.
- The resampler carries filter delays across calls and restarts its Q16 phase
  for each batch. At standard SILK rates, use full 10 or 20 ms chunks for
  the nominal sample count. A trailing sample in a down2 stage is discarded.
- The fractional IIR/FIR interpolator uses six 16-bit history samples. The
  SDK copies additional bytes through its word array. Rust stores the six
  samples that the FIR reads.
- Above 48 kHz, the SDK advances the output pointer by a rounded Q16 stride.
  A short chunk can leave an unwritten slot or request post-upsample input
  the inner kernel did not produce. Preserve caller buffer contents in
  unwritten slots and reject a batch that would read unwritten scratch data.
- The range decoder zero-pads four-byte lookahead. Check consumed length and
  final padding at the SDK boundaries. An LBRR terminator requires a suffix.
  The SDK encoder can omit the suffix when its output buffer is too small.
  SILK has no checksum, so a byte flip can still produce a valid packet.
- A pulse block can signal up to seven LSB escape layers. Widen before taking
  the magnitude of signed 8-bit pulses, since `-128` has magnitude `128`.
  Decode shell splits in depth-first order and select the first rate level
  when the estimated bit costs tie.
- Preserve the LPC inverse-gain step-down algorithm's approximate reciprocal,
  signed high-word products, and Q24-to-Q16 rounding. Instability leaves a
  partial Q30 gain, and zero Q30 gain can still accompany a stable result.
- Keep the SDK's `98369` peak cap in NLSF-to-LPC conversion. The wide expander
  truncates its full-word product. The Q12 stability expander rounds its
  wrapping 32-bit product and follows the SDK's retry schedule, starting at
  unity chirp and falling back to zero coefficients if retries are exhausted.
- Decode subframe gains with the packet's absolute or delta index mode. The
  SDK caps the logarithm used for gain reconstruction and carries the full
  accumulated index forward across conditional frames.
- The decoder advances its LTP write position only for voiced subframes. At
  rewhitening points, validate the lag against both the LTP span and LPC order.
- Rate changes clear the maximum-frame PCM prefix and LPC delay prefix and
  restart output resampling. PLC and CNG reset rate-dependent state on use.
- PLC can start with a lag smaller than half the tap count after reset. Rust
  skips the unused taps past the LTP allocation. The oracle rejects that
  out-of-bounds SDK case, and a Rust-only test covers initial loss at 24 kHz.
