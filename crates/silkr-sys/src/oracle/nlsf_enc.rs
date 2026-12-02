//! Reference calls for LPC analysis, NLSF quantization, and LTP vector search.

use super::MAX_INTERNAL_SAMPLES;

const PREDICTION_SETS: usize = 2;
const MAX_STAGES: usize = 10;
const NLSF_RANGE: core::ops::Range<i32> = 0..1 << 15;
const SUBFRAMES: usize = 4;
const LTP_ORDER: usize = 5;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Settings {
    pub signal: i32,
    pub complexity: i32,
    pub speech_activity_q8: i32,
    pub sparseness_q8: i32,
    pub use_interpolation: i32,
    pub interpolation_q2: i32,
    pub first_frame_after_reset: i32,
}

pub struct QuantizedNlsf<const ORDER: usize> {
    pub indices: [i32; MAX_STAGES],
    pub frequencies_q15: [i32; ORDER],
}

mod ffi {
    use super::Settings;

    unsafe extern "C" {
        #[link_name = "SKP_Silk_NLSF_VQ_weights_laroia"]
        pub(super) fn weights(output: *mut i32, frequencies: *const i32, order: i32);
        #[link_name = "silkr_oracle_encode_nlsf"]
        pub(super) fn encode(
            indices: *mut i32,
            frequencies: *mut i32,
            previous: *const i32,
            weights: *const i32,
            order: i32,
            signal: i32,
            complexity: i32,
            rate_weight: i32,
            fluctuation_weight: i32,
            deactivate_fluctuation: i32,
        );
        #[link_name = "silkr_oracle_process_nlsfs"]
        pub(super) fn process(
            indices: *mut i32,
            coefficients: *mut i16,
            frequencies: *mut i32,
            previous: *const i32,
            rate_khz: i32,
            order: i32,
            settings: *const Settings,
        );
        #[link_name = "silkr_oracle_find_lpc"]
        pub(super) fn find_lpc(
            output: *mut i32,
            interpolation: *mut i32,
            previous: *const i32,
            use_interpolation: i32,
            order: i32,
            input: *const i16,
            subframe_length: i32,
            valid: *mut i32,
        );
        #[link_name = "SKP_Silk_VQ_WMat_EC_FIX"]
        pub(super) fn nearest_weighted(
            index: *mut i32,
            cost: *mut i32,
            input: *const i16,
            weights: *const i32,
            vectors: *const i16,
            lengths: *const i16,
            weight: i32,
            count: i32,
        );
    }
}

pub fn laroia_weights<const ORDER: usize>(frequencies: &[i32; ORDER]) -> [i32; ORDER] {
    validate_frequencies(frequencies);
    let mut output = [0; ORDER];
    // SAFETY: Both arrays have the same positive even order.
    unsafe { ffi::weights(output.as_mut_ptr(), frequencies.as_ptr(), ORDER as i32) };
    output
}

pub fn encode<const ORDER: usize>(
    frequencies: &[i32; ORDER],
    previous: &[i32; ORDER],
    weights: &[i32; ORDER],
    signal: i32,
    complexity: i32,
    rate_weight: i32,
    fluctuation_weight: Option<i32>,
) -> QuantizedNlsf<ORDER> {
    validate_frequencies(frequencies);
    validate_frequencies(previous);
    assert!((0..=1).contains(&signal) && (0..=2).contains(&complexity));
    let positive_halfword = 0..=i32::from(i16::MAX);
    assert!(positive_halfword.contains(&rate_weight));
    assert!(positive_halfword.contains(&fluctuation_weight.unwrap_or(0)));
    assert!(
        weights
            .iter()
            .all(|weight| positive_halfword.contains(weight))
    );
    let mut output = QuantizedNlsf {
        indices: [0; MAX_STAGES],
        frequencies_q15: *frequencies,
    };
    // SAFETY: The validated selectors identify an SDK codebook and a supported
    // beam width. All vector buffers have ORDER elements and indices has room
    // for the largest codebook path.
    unsafe {
        ffi::encode(
            output.indices.as_mut_ptr(),
            output.frequencies_q15.as_mut_ptr(),
            previous.as_ptr(),
            weights.as_ptr(),
            ORDER as i32,
            signal,
            complexity,
            rate_weight,
            fluctuation_weight.unwrap_or(0),
            i32::from(fluctuation_weight.is_none()),
        )
    };
    output
}

pub fn process<const ORDER: usize>(
    frequencies: &[i32; ORDER],
    previous: &[i32; ORDER],
    rate_khz: i32,
    settings: Settings,
) -> (QuantizedNlsf<ORDER>, [[i16; ORDER]; PREDICTION_SETS]) {
    validate_frequencies(frequencies);
    validate_frequencies(previous);
    assert!(matches!((rate_khz, ORDER), (8, 10) | (12 | 16 | 24, 16)));
    assert!((0..=1).contains(&settings.signal) && (0..=2).contains(&settings.complexity));
    assert!((0..=256).contains(&settings.speech_activity_q8));
    assert!((0..=256).contains(&settings.sparseness_q8));
    assert!((0..=4).contains(&settings.interpolation_q2));
    assert!((0..=1).contains(&settings.use_interpolation));
    assert!((0..=1).contains(&settings.first_frame_after_reset));
    let mut output = QuantizedNlsf {
        indices: [0; MAX_STAGES],
        frequencies_q15: *frequencies,
    };
    let mut coefficients = [[0; ORDER]; PREDICTION_SETS];
    // SAFETY: The rate and settings select initialized SDK codebooks and bound
    // interpolation. The bridge writes MAX_STAGES indices and two ORDER rows.
    unsafe {
        ffi::process(
            output.indices.as_mut_ptr(),
            coefficients.as_flattened_mut().as_mut_ptr(),
            output.frequencies_q15.as_mut_ptr(),
            previous.as_ptr(),
            rate_khz,
            ORDER as i32,
            &settings,
        )
    };
    (output, coefficients)
}

pub fn find_lpc<const ORDER: usize>(
    input: &[i16],
    subframe_length: usize,
    previous: &[i32; ORDER],
    use_interpolation: bool,
) -> Option<([i32; ORDER], usize)> {
    validate_frequencies(previous);
    assert!((ORDER + 1..=ORDER + MAX_INTERNAL_SAMPLES / SUBFRAMES).contains(&subframe_length));
    assert_eq!(input.len(), SUBFRAMES * subframe_length);
    let (mut output, mut interpolation, mut valid) = ([0; ORDER], 0, 1);
    // SAFETY: Input holds four complete history-prefixed subframes within
    // SDK bounds. The reference bridge guards the Burg and A2NLSF divisions.
    unsafe {
        ffi::find_lpc(
            output.as_mut_ptr(),
            &mut interpolation,
            previous.as_ptr(),
            i32::from(use_interpolation),
            ORDER as i32,
            input.as_ptr(),
            subframe_length as i32,
            &mut valid,
        )
    };
    (valid != 0).then_some((output, interpolation as usize))
}

pub fn nearest_weighted(
    input: &[i16; LTP_ORDER],
    weights: &[[i32; LTP_ORDER]; LTP_ORDER],
    vectors: &[[i16; LTP_ORDER]],
    lengths: &[i16],
    weight: i32,
) -> (usize, i32) {
    assert!(!vectors.is_empty() && vectors.len() == lengths.len());
    let count = i32::try_from(lengths.len()).expect("SDK vector count fits i32");
    let (mut index, mut cost) = (0, 0);
    // SAFETY: The matrix has five rows of five words, and vectors contains
    // one five-tap row for each of the count code lengths.
    unsafe {
        ffi::nearest_weighted(
            &mut index,
            &mut cost,
            input.as_ptr(),
            weights.as_flattened().as_ptr(),
            vectors.as_flattened().as_ptr(),
            lengths.as_ptr(),
            weight,
            count,
        )
    };
    (index as usize, cost)
}

fn validate_frequencies<const ORDER: usize>(frequencies: &[i32; ORDER]) {
    assert!(matches!(ORDER, 10 | 16));
    assert!(frequencies.iter().all(|f| NLSF_RANGE.contains(f)));
}
