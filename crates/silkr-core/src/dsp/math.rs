//! Logarithm, exponent, and sigmoid approximations.

// Derived from the Skype SILK SDK 1.0.9 fixed-point implementation.
// Copyright (c) 2006-2012, Skype Limited. See NOTICE for license terms.

use crate::fixed::{add_rshift32, clz32, mla32, ror32, smlawb, smulbb};

/// Approximates 128 * log2 for positive linear inputs.
pub(crate) fn lin2log(input: i32) -> i32 {
    let zeros = clz32(input);
    let fraction = ror32(input, 24 - zeros) & 0x7f;
    ((31 - zeros) << 7) + smlawb(fraction, fraction * (128 - fraction), 179)
}

/// Converts a Q7 logarithm to the linear scale with saturation.
pub(crate) fn log2lin(log_q7: i32) -> i32 {
    if log_q7 < 0 {
        return 0;
    }
    if log_q7 >= 31 << 7 {
        return i32::MAX;
    }

    let base = 1 << (log_q7 >> 7);
    let fraction = log_q7 & 0x7f;
    let correction = smlawb(fraction, fraction * (128 - fraction), -174);
    if log_q7 < 2048 {
        add_rshift32(base, base * correction, 7)
    } else {
        mla32(base, base >> 7, correction)
    }
}

const SIGMOID_SLOPE_Q10: [i32; 6] = [237, 153, 73, 30, 12, 7];
const SIGMOID_POS_Q15: [i32; 6] = [16384, 23955, 28861, 31213, 32178, 32548];
const SIGMOID_NEG_Q15: [i32; 6] = [16384, 8812, 3906, 1554, 589, 219];

pub(crate) fn sigm_q15(input_q5: i32) -> i32 {
    // Clip before taking the magnitude so the full signed range is defined.
    if input_q5 <= -6 * 32 {
        return 0;
    }
    if input_q5 >= 6 * 32 {
        return i32::from(i16::MAX);
    }

    let magnitude = input_q5.unsigned_abs();
    let index = (magnitude >> 5) as usize;
    let correction = smulbb(SIGMOID_SLOPE_Q10[index], (magnitude & 31) as i32);
    if input_q5 < 0 {
        SIGMOID_NEG_Q15[index] - correction
    } else {
        SIGMOID_POS_Q15[index] + correction
    }
}
