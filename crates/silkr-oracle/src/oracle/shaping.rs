//! Reference calls for the encoder noise shaping stages.

use super::{MAX_INTERNAL_SAMPLES, PcmBuffer};

const SUBFRAMES: usize = 4;
const MAX_SHAPING_ORDER: usize = 16;
const LTP_BUFFER_LENGTH: usize = 512;
const MAX_PITCH_RESIDUAL: usize = 2 * MAX_INTERNAL_SAMPLES + 2 * 24;

#[derive(Clone, Copy)]
#[repr(C)]
pub struct Settings {
    pub rate_khz: i32,
    pub complexity: i32,
}

impl Settings {
    fn validate(self) -> usize {
        assert!(matches!(self.rate_khz, 8 | 12 | 16 | 24));
        assert!((0..=2).contains(&self.complexity));
        20 * self.rate_khz as usize
    }
}

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct Input {
    pub snr_db_q7: i32,
    pub buffered_ms: i32,
    pub fec_snr_comp_q8: i32,
    pub speech_activity_q8: i32,
    pub ltp_correlation_q15: i32,
    pub prediction_gain_q16: i32,
    pub quality_q15: [i32; 4],
    pub tilt_q15: i32,
    pub signal: i32,
    pub lags: [i32; SUBFRAMES],
}

#[derive(Debug, Default)]
#[repr(C)]
pub struct Layout {
    pub lookahead: i32,
    pub window: i32,
    pub order: i32,
    pub warping_q16: i32,
}

#[derive(Debug, Default)]
#[repr(C)]
pub struct History {
    pub average_gain_q16: i32,
    pub harmonic_boost_q16: i32,
    pub harmonic_shape_gain_q16: i32,
    pub tilt_q16: i32,
}

#[derive(Debug)]
#[repr(C)]
pub struct Prefilter {
    pub ltp: [i16; LTP_BUFFER_LENGTH],
    pub ar_q14: [i32; MAX_SHAPING_ORDER + 1],
    pub ltp_index: i32,
    pub lf_ar_q12: i32,
    pub lf_ma_q12: i32,
    pub harmonic_hp: i32,
    pub previous_lag: i32,
}

impl Default for Prefilter {
    fn default() -> Self {
        Self {
            ltp: [0; LTP_BUFFER_LENGTH],
            ar_q14: [0; MAX_SHAPING_ORDER + 1],
            ltp_index: 0,
            lf_ar_q12: 0,
            lf_ma_q12: 0,
            harmonic_hp: 0,
            previous_lag: 100,
        }
    }
}

#[derive(Debug, Default)]
#[repr(C)]
pub struct Parameters {
    pub gains_q16: [i32; SUBFRAMES],
    pub pre_gains_q14: [i32; SUBFRAMES],
    pub analysis_ar_q13: [[i16; MAX_SHAPING_ORDER]; SUBFRAMES],
    pub synthesis_ar_q13: [[i16; MAX_SHAPING_ORDER]; SUBFRAMES],
    pub lf_shaping_q14: [i32; SUBFRAMES],
    pub harmonic_boost_q14: [i32; SUBFRAMES],
    pub harmonic_shape_gain_q14: [i32; SUBFRAMES],
    pub tilt_q14: [i32; SUBFRAMES],
    pub current_snr_db_q7: i32,
    pub input_quality_q14: i32,
    pub coding_quality_q14: i32,
    pub sparseness_q8: i32,
    pub quant_offset: i32,
}

unsafe extern "C" {
    fn silkr_oracle_shaping_prepare(
        out: *mut Input,
        layout: *mut Layout,
        residual: *mut i16,
        pcm: *const i16,
        settings: *const Settings,
        bitrate: i32,
    ) -> i32;
    fn silkr_oracle_shaping_run(
        out: *mut Parameters,
        weighted: *mut i16,
        history: *mut History,
        prefilter: *mut Prefilter,
        settings: *const Settings,
        input: *const Input,
        pcm: *const i16,
        residual: *const i16,
    );
}

/// Runs SDK bitrate control, VAD, and pitch estimation on history and current PCM.
/// Returns the shaping layout and copies the current frame of pitch residual.
pub fn prepare(
    pcm: &[i16],
    residual: &mut [i16],
    settings: Settings,
    bitrate: i32,
) -> (Input, Layout) {
    let frame = settings.validate();
    let rate = settings.rate_khz as usize;
    assert_eq!(pcm.len(), 2 * frame + 5 * rate);
    assert_eq!(residual.len(), frame);
    assert!((5000..=100000).contains(&bitrate));
    let mut scratch = PcmBuffer([0; MAX_PITCH_RESIDUAL]);
    let mut input = Input::default();
    let mut layout = Layout::default();
    // SAFETY: The input contains the SDK history, frame and lookahead.
    // Scratch covers the largest pitch window, and both records match C.
    let status = unsafe {
        silkr_oracle_shaping_prepare(
            &mut input,
            &mut layout,
            scratch.0.as_mut_ptr(),
            pcm.as_ptr(),
            &settings,
            bitrate,
        )
    };
    assert_eq!(status, 0, "SDK shaping setup failed");
    residual.copy_from_slice(&scratch.0[frame..2 * frame]);
    (input, layout)
}

pub fn run(
    pcm: &[i16],
    residual: &[i16],
    weighted: &mut [i16],
    settings: Settings,
    input: &Input,
    history: &mut History,
    prefilter: &mut Prefilter,
) -> Parameters {
    let frame = settings.validate();
    let lookahead_ms = if settings.complexity == 0 { 3 } else { 5 };
    assert_eq!(
        pcm.len(),
        frame + 2 * lookahead_ms * settings.rate_khz as usize
    );
    assert_eq!(residual.len(), frame);
    assert_eq!(weighted.len(), frame);
    assert!((0..=4096).contains(&input.snr_db_q7));
    assert!((0..=100).contains(&input.buffered_ms));
    assert!((0..=1536).contains(&input.fec_snr_comp_q8));
    assert!((0..=256).contains(&input.speech_activity_q8));
    assert!((0..=32768).contains(&input.ltp_correlation_q15));
    assert!(input.prediction_gain_q16 >= 0);
    assert!(input.quality_q15.iter().all(|&q| (0..=32767).contains(&q)));
    assert!(i16::try_from(input.tilt_q15).is_ok());
    assert!(matches!(input.signal, 0 | 1));
    let min_lag = i32::from(input.signal == 0);
    let max_lag = MAX_INTERNAL_SAMPLES as i32;
    assert!(
        input
            .lags
            .iter()
            .all(|lag| (min_lag..=max_lag).contains(lag))
    );
    assert!((0..=max_lag).contains(&prefilter.previous_lag));
    assert!((0..LTP_BUFFER_LENGTH as i32).contains(&prefilter.ltp_index));
    assert!(i16::try_from(prefilter.harmonic_hp).is_ok());

    let mut scratch = PcmBuffer([0; MAX_INTERNAL_SAMPLES + 1]);
    // Preserve the halfword alignment used by the SDK's energy accumulation.
    let offset = usize::from(residual.as_ptr().align_offset(4) != 0);
    let residual_copy = &mut scratch.0[offset..offset + frame];
    residual_copy.copy_from_slice(residual);
    let mut output = Parameters::default();
    // SAFETY: The validated rate and complexity determine each read and write
    // span. Both PCM windows and all FFI records cover those spans, the voiced
    // lag divisors are nonzero, and the carried ring index is in bounds.
    unsafe {
        silkr_oracle_shaping_run(
            &mut output,
            weighted.as_mut_ptr(),
            history,
            prefilter,
            &settings,
            input,
            pcm.as_ptr(),
            residual_copy.as_ptr(),
        )
    };
    output
}
