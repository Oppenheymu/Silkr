//! Reference calls for pitch tables, sine windows, and encoder lag search.

use super::{MAX_INTERNAL_SAMPLES, PcmBuffer};

const SUBFRAMES: usize = 4;
const MAX_LOOKAHEAD: usize = 2 * 24;
const MAX_INPUT: usize = 2 * MAX_INTERNAL_SAMPLES + MAX_LOOKAHEAD;
const MAX_WINDOW: usize = 120;

#[repr(C)]
pub struct Tables {
    pub stage2: [[i16; 11]; SUBFRAMES],
    pub stage3: [[i16; 34]; SUBFRAMES],
    pub offsets: [i16; 3],
    pub sizes: [i16; 3],
    pub ranges: [[[i16; 2]; SUBFRAMES]; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Settings {
    pub rate_khz: i32,
    pub complexity: i32,
    pub speech_activity_q8: i32,
    pub previous_signal: i32,
    pub input_tilt_q15: i32,
}

#[derive(Clone, Copy)]
pub struct Search {
    pub rate_khz: i32,
    pub complexity: i32,
    pub threshold_q16: i32,
    pub threshold_q15: i16,
    pub for_ljc: bool,
}

#[repr(C)]
#[derive(Debug, Default)]
pub struct Result {
    pub signal: i32,
    pub pitch_out: [i32; SUBFRAMES],
    pub lag_index: i32,
    pub contour_index: i32,
    pub correlation_q15: i32,
    pub previous_lag: i32,
    pub prediction_gain_q16: i32,
}

unsafe extern "C" {
    fn silkr_oracle_pitch_tables(output: *mut Tables);
    fn silkr_oracle_pitch_analysis(
        output: *mut Result,
        input: *const i16,
        rate_khz: i32,
        complexity: i32,
        threshold_q16: i32,
        threshold_q15: i32,
        for_ljc: i32,
    );
    fn silkr_oracle_find_pitch_lags(
        output: *mut Result,
        residual: *mut i16,
        input: *const i16,
        settings: *const Settings,
    );
    #[link_name = "SKP_Silk_apply_sine_window"]
    fn sine_window(output: *mut i16, input: *const i16, window_type: i32, length: i32);
    #[link_name = "SKP_FIX_P_Ana_find_scaling"]
    fn find_scaling(input: *const i16, length: i32, sum_length: i32) -> i32;
}

pub fn tables() -> Tables {
    let mut output = Tables {
        stage2: [[0; 11]; SUBFRAMES],
        stage3: [[0; 34]; SUBFRAMES],
        offsets: [0; 3],
        sizes: [0; 3],
        ranges: [[[0; 2]; SUBFRAMES]; 3],
    };
    // SAFETY: The C struct matches the dimensions and layout of Tables.
    unsafe { silkr_oracle_pitch_tables(&mut output) };
    output
}

pub fn apply_sine_window(output: &mut [i16], input: &[i16], rising: bool) {
    let length = input.len();
    assert!((16..=MAX_WINDOW).contains(&length) && length.is_multiple_of(4));
    assert_eq!(output.len(), length);
    let mut aligned = PcmBuffer([0; MAX_WINDOW]);
    aligned.0[..length].copy_from_slice(input);
    // SAFETY: Input is word-aligned and both buffers cover a supported window.
    unsafe {
        sine_window(
            output.as_mut_ptr(),
            aligned.0.as_ptr(),
            if rising { 1 } else { 2 },
            length as i32,
        )
    };
}

pub fn scaling_shift(input: &[i16], sum_length: usize) -> u32 {
    assert!((1..=MAX_INPUT).contains(&input.len()));
    assert!((1..=input.len()).contains(&sum_length));
    // SAFETY: The input slice covers all samples and both lengths fit SDK operands.
    unsafe { find_scaling(input.as_ptr(), input.len() as i32, sum_length as i32) as u32 }
}

pub fn analyze(input: &[i16], settings: Search, previous_lag: i32, correlation_q15: i32) -> Result {
    validate_history(
        settings.rate_khz,
        settings.complexity,
        previous_lag,
        correlation_q15,
    );
    assert_eq!(input.len(), 40 * settings.rate_khz as usize);
    assert!((0..=1 << 16).contains(&settings.threshold_q16));
    assert!(settings.threshold_q15 >= 0);
    let mut aligned = PcmBuffer([0; MAX_INPUT]);
    aligned.0[..input.len()].copy_from_slice(input);
    let mut output = Result {
        previous_lag,
        correlation_q15,
        ..Result::default()
    };
    // SAFETY: The aligned input covers the two frames, the search selectors are
    // in range, and Result provides writable storage for all SDK outputs.
    unsafe {
        silkr_oracle_pitch_analysis(
            &mut output,
            aligned.0.as_ptr(),
            settings.rate_khz,
            settings.complexity,
            settings.threshold_q16,
            i32::from(settings.threshold_q15),
            i32::from(settings.for_ljc),
        )
    };
    output
}

pub fn find_pitch_lags(
    input: &[i16],
    residual: &mut [i16],
    settings: Settings,
    previous_lag: i32,
    correlation_q15: i32,
) -> Result {
    validate_history(
        settings.rate_khz,
        settings.complexity,
        previous_lag,
        correlation_q15,
    );
    assert!((0..=256).contains(&settings.speech_activity_q8));
    assert!((0..=1).contains(&settings.previous_signal));
    assert!(i16::try_from(settings.input_tilt_q15).is_ok());
    let length = input.len();
    assert_eq!(length, 42 * settings.rate_khz as usize);
    assert_eq!(residual.len(), length);
    let mut aligned = PcmBuffer([0; MAX_INPUT]);
    aligned.0[..length].copy_from_slice(input);
    let mut filtered = PcmBuffer([0; MAX_INPUT]);
    let mut output = Result {
        previous_lag,
        correlation_q15,
        ..Result::default()
    };
    // SAFETY: The aligned buffers cover both frames and the lookahead; the
    // validated settings initialize all SDK state fields used by the search.
    unsafe {
        silkr_oracle_find_pitch_lags(
            &mut output,
            filtered.0.as_mut_ptr(),
            aligned.0.as_ptr(),
            &settings,
        )
    };
    residual.copy_from_slice(&filtered.0[..length]);
    output
}

fn validate_history(rate_khz: i32, complexity: i32, previous_lag: i32, correlation_q15: i32) {
    assert!(matches!(rate_khz, 8 | 12 | 16 | 24));
    assert!((0..=2).contains(&complexity));
    assert!((0..=20 * rate_khz).contains(&previous_lag));
    assert!((0..=i32::from(i16::MAX)).contains(&correlation_q15));
}
