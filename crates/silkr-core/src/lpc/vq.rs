//! Matrix-weighted vector quantization for the five LTP taps.

// Derived from the Skype SILK SDK 1.0.9 fixed-point implementation.
// Copyright (c) 2006-2012, Skype Limited. See NOTICE for license terms.

use crate::codec::define::LTP_ORDER;
use crate::fixed::{lshift32, smlawb, smulbb};

/// Returns the first minimum's index and Q14 rate-distortion cost.
pub(crate) fn nearest_weighted(
    input_q14: &[i16; LTP_ORDER],
    weights_q18: &[[i32; LTP_ORDER]; LTP_ORDER],
    vectors_q14: &[[i16; LTP_ORDER]],
    lengths_q6: &[i16],
    rate_weight_q8: i32,
) -> (usize, i32) {
    assert!(!vectors_q14.is_empty() && vectors_q14.len() == lengths_q6.len());
    let mut best = (0, i32::MAX);
    for (index, (vector, &length)) in vectors_q14.iter().zip(lengths_q6).enumerate() {
        let difference: [i32; LTP_ORDER] =
            core::array::from_fn(|i| i32::from(input_q14[i].wrapping_sub(vector[i])));
        let mut cost = smulbb(rate_weight_q8, i32::from(length));
        for (i, row) in weights_q18.iter().enumerate() {
            // The symmetric cross terms are counted twice after each product
            // has been shifted. Only the upper triangle contributes.
            let mut cross_q16 = 0;
            for (&weight, &delta) in row[i + 1..].iter().zip(&difference[i + 1..]) {
                cross_q16 = smlawb(cross_q16, weight, delta);
            }
            let row_q16 = smlawb(lshift32(cross_q16, 1), row[i], difference[i]);
            cost = smlawb(cost, row_q16, difference[i]);
        }
        if cost < best.1 {
            best = (index, cost);
        }
    }
    best
}
