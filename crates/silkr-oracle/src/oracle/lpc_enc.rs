//! Reference calls for encoder LPC analysis and correlation algebra.

use super::{MAX_INTERNAL_SAMPLES, PcmBuffer};

const MAX_ORDER: usize = 16;
const MAX_SUBFRAMES: usize = 4;
const MAX_BURG_SAMPLES: usize = MAX_INTERNAL_SAMPLES + MAX_SUBFRAMES * MAX_ORDER;
const MAX_MATRIX_SAMPLES: usize = MAX_INTERNAL_SAMPLES + MAX_ORDER - 1;

mod ffi {
    unsafe extern "C" {
        #[link_name = "SKP_Silk_autocorr"]
        pub(super) fn autocorr(out: *mut i32, shift: *mut i32, pcm: *const i16, n: i32, taps: i32);
        #[link_name = "SKP_Silk_warped_autocorrelation_FIX"]
        pub(super) fn warped(
            out: *mut i32,
            shift: *mut i32,
            pcm: *const i16,
            warp: i16,
            n: i32,
            order: i32,
        );
        #[link_name = "SKP_Silk_corrMatrix_FIX"]
        pub(super) fn matrix(
            pcm: *const i16,
            n: i32,
            order: i32,
            headroom: i32,
            out: *mut i32,
            shift: *mut i32,
        );
        #[link_name = "SKP_Silk_corrVector_FIX"]
        pub(super) fn vector(
            pcm: *const i16,
            target: *const i16,
            n: i32,
            order: i32,
            out: *mut i32,
            shift: i32,
        );
        #[link_name = "SKP_Silk_regularize_correlations_FIX"]
        pub(super) fn regularize(matrix: *mut i32, energy: *mut i32, noise: i32, order: i32);
        #[link_name = "silkr_oracle_solve_ldl"]
        pub(super) fn solve(matrix: *mut i32, order: i32, target: *const i32, out: *mut i32)
        -> i32;
        #[link_name = "SKP_Silk_schur"]
        pub(super) fn schur(out: *mut i16, corr: *const i32, order: i32) -> i32;
        #[link_name = "silkr_oracle_schur64"]
        pub(super) fn schur64(out: *mut i32, corr: *const i32, order: i32, valid: *mut i32) -> i32;
        #[link_name = "SKP_Silk_k2a"]
        pub(super) fn k2a(out: *mut i32, rc: *const i16, order: i32);
        #[link_name = "SKP_Silk_k2a_Q16"]
        pub(super) fn k2a_q16(out: *mut i32, rc: *const i32, order: i32);
        #[link_name = "silkr_oracle_burg"]
        pub(super) fn burg(
            residual: *mut i32,
            q: *mut i32,
            out: *mut i32,
            pcm: *const i16,
            subframe: i32,
            count: i32,
            noise: i32,
            order: i32,
            valid: *mut i32,
        );
        #[link_name = "silkr_oracle_a2nlsf"]
        pub(super) fn a2nlsf(out: *mut i32, coefficients: *mut i32, order: i32, valid: *mut i32);
    }
}

pub fn autocorr(input: &[i16], output: &mut [i32]) -> i32 {
    assert!(!input.is_empty() && input.len() <= MAX_BURG_SAMPLES && !output.is_empty());
    let taps = output.len().min(input.len());
    let mut shift = 0;
    // SAFETY: The SDK reads input.len() samples and writes at most taps words.
    unsafe {
        ffi::autocorr(
            output.as_mut_ptr(),
            &mut shift,
            input.as_ptr(),
            input.len() as i32,
            taps as i32,
        )
    };
    shift
}

pub fn warped_autocorr(input: &[i16], warping_q16: i16, output: &mut [i32]) -> i32 {
    let order = output.len().checked_sub(1).expect("at least one tap");
    assert!(input.len() <= MAX_BURG_SAMPLES && order <= MAX_ORDER && order.is_multiple_of(2));
    let mut shift = 0;
    // SAFETY: The SDK reads input.len() samples and writes order + 1 words.
    unsafe {
        ffi::warped(
            output.as_mut_ptr(),
            &mut shift,
            input.as_ptr(),
            warping_q16,
            input.len() as i32,
            order as i32,
        )
    };
    shift
}

pub fn corr_matrix(
    input: &[i16],
    length: usize,
    order: usize,
    headroom: u32,
    min_shift: u32,
    matrix: &mut [i32],
) -> u32 {
    assert!((2..=MAX_ORDER).contains(&order) && (1..=MAX_INTERNAL_SAMPLES).contains(&length));
    assert_eq!(input.len(), length + order - 1);
    assert_eq!(matrix.len(), order * order);
    assert!(headroom <= 16 && min_shift < 32);
    let mut shift = min_shift as i32;
    let (padded, start) = padded_pcm(input);
    // SAFETY: The matrix has order squared words. The PCM window has the
    // required lag history, plus a guard sample for the final pointer step.
    unsafe {
        ffi::matrix(
            padded.0[start..].as_ptr(),
            length as i32,
            order as i32,
            headroom as i32,
            matrix.as_mut_ptr(),
            &mut shift,
        )
    };
    shift as u32
}

pub fn corr_vector(input: &[i16], target: &[i16], shift: u32, output: &mut [i32]) {
    let order = output.len();
    assert!(
        (1..=MAX_ORDER).contains(&order)
            && (1..=MAX_INTERNAL_SAMPLES).contains(&target.len())
            && shift < 32
    );
    assert_eq!(input.len(), target.len() + order - 1);
    let (padded, start) = padded_pcm(input);
    // SAFETY: The source and target cover each lag, including a guard sample
    // for the SDK's final source pointer step. Output has order words.
    unsafe {
        ffi::vector(
            padded.0[start..].as_ptr(),
            target.as_ptr(),
            target.len() as i32,
            order as i32,
            output.as_mut_ptr(),
            shift as i32,
        )
    };
}

fn padded_pcm(input: &[i16]) -> (PcmBuffer<{ MAX_MATRIX_SAMPLES + 3 }>, usize) {
    let mut padded = PcmBuffer([0; MAX_MATRIX_SAMPLES + 3]);
    let start = 2 + ((input.as_ptr().addr() & 2) >> 1);
    padded.0[start..start + input.len()].copy_from_slice(input);
    (padded, start)
}

pub fn regularize(matrix: &mut [i32], energy: &mut i32, noise: i32, order: usize) {
    assert!((1..=MAX_ORDER).contains(&order) && matrix.len() == order * order);
    // SAFETY: The SDK writes the order diagonal entries and one energy word.
    unsafe { ffi::regularize(matrix.as_mut_ptr(), energy, noise, order as i32) };
}

pub fn solve_ldl(matrix: &mut [i32], target: &[i32], output: &mut [i32]) -> Option<()> {
    let size = target.len();
    assert!((1..=MAX_ORDER).contains(&size));
    assert_eq!(matrix.len(), size * size);
    assert_eq!(output.len(), size);
    // SAFETY: The buffers cover all SDK reads and writes. The bridge checks
    // that factorization initializes all pivots before the solve.
    let valid = unsafe {
        ffi::solve(
            matrix.as_mut_ptr(),
            size as i32,
            target.as_ptr(),
            output.as_mut_ptr(),
        )
    };
    (valid != 0).then_some(())
}

pub fn schur(correlations: &[i32], output: &mut [i16]) -> i32 {
    let order = output.len();
    assert!(order <= MAX_ORDER && correlations.len() == order + 1);
    // SAFETY: The SDK reads order + 1 words and writes order halfwords.
    unsafe { ffi::schur(output.as_mut_ptr(), correlations.as_ptr(), order as i32) }
}

pub fn schur64(correlations: &[i32], output: &mut [i32]) -> Option<i32> {
    let order = output.len();
    assert!(order <= MAX_ORDER && correlations.len() == order + 1);
    let mut valid = 1;
    // SAFETY: The buffers cover all correlations and reflections, and the
    // bridge guards undefined division operands.
    let residual = unsafe {
        ffi::schur64(
            output.as_mut_ptr(),
            correlations.as_ptr(),
            order as i32,
            &mut valid,
        )
    };
    (valid != 0).then_some(residual)
}

pub fn k2a(reflections_q15: &[i16], output: &mut [i32]) {
    assert_eq!(reflections_q15.len(), output.len());
    assert!(output.len() <= MAX_ORDER);
    // SAFETY: Input and output have the same validated order.
    unsafe {
        ffi::k2a(
            output.as_mut_ptr(),
            reflections_q15.as_ptr(),
            output.len() as i32,
        )
    };
}

pub fn k2a_q16(reflections_q16: &[i32], output: &mut [i32]) {
    assert_eq!(reflections_q16.len(), output.len());
    assert!(output.len() <= MAX_ORDER);
    // SAFETY: Input and output have the same validated order.
    unsafe {
        ffi::k2a_q16(
            output.as_mut_ptr(),
            reflections_q16.as_ptr(),
            output.len() as i32,
        )
    };
}

pub fn modified_burg(
    input: &[i16],
    subframe_length: usize,
    noise: i32,
    output: &mut [i32],
) -> Option<(i32, i32)> {
    let order = output.len();
    assert!((1..=MAX_ORDER).contains(&order));
    assert!(subframe_length > order && input.len().is_multiple_of(subframe_length));
    let count = input.len() / subframe_length;
    assert!((1..=MAX_SUBFRAMES).contains(&count) && input.len() <= MAX_BURG_SAMPLES);
    let (mut residual, mut q, mut valid) = (0, 0, 1);
    // SAFETY: The shape fits the SDK's work arrays and the bridge guards
    // undefined division operands. All output pointers are writable.
    unsafe {
        ffi::burg(
            &mut residual,
            &mut q,
            output.as_mut_ptr(),
            input.as_ptr(),
            subframe_length as i32,
            count as i32,
            noise,
            order as i32,
            &mut valid,
        )
    };
    (valid != 0).then_some((residual, q))
}

pub fn lpc_to_nlsf(coefficients_q16: &mut [i32], output: &mut [i32]) -> Option<()> {
    let order = coefficients_q16.len();
    assert!((2..=MAX_ORDER).contains(&order) && order.is_multiple_of(2));
    assert_eq!(output.len(), order);
    let mut valid = 1;
    // SAFETY: Both buffers have the validated even order. The bridge guards
    // undefined interpolation divisions.
    unsafe {
        ffi::a2nlsf(
            output.as_mut_ptr(),
            coefficients_q16.as_mut_ptr(),
            order as i32,
            &mut valid,
        )
    };
    (valid != 0).then_some(())
}
