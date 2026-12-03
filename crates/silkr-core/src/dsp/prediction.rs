//! Sample prediction and reconstruction shared by the encoder and decoder.

// Derived from the Skype SILK SDK 1.0.9 fixed-point implementation.
// Copyright (c) 2006-2012, Skype Limited. See NOTICE for license terms.

use crate::fixed::{rshift_round32, sat16, smlawb, smulww};

/// Multiplies the newest history sample by the first coefficient.
pub(crate) fn prediction_tap_sum(history: &[i32], coefficients: &[i16]) -> i32 {
    debug_assert_eq!(history.len(), coefficients.len());
    history
        .iter()
        .rev()
        .zip(coefficients)
        .fold(0, |prediction, (&sample, &coefficient)| {
            smlawb(prediction, sample, i32::from(coefficient))
        })
}

pub(crate) fn scale_to_pcm(sample_q10: i32, gain_q16: i32) -> i16 {
    sat16(rshift_round32(smulww(sample_q10, gain_q16), 10))
}
