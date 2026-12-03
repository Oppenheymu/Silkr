//! Reference calls for encoder prediction and gain processing.

use super::{MAX_INTERNAL_SAMPLES, PcmBuffer};

mod stages;
pub use stages::{covariance_energy, find_ltp, lpc_energy, ltp_filter, ltp_scale, quantize_ltp};

const SUBFRAMES: usize = 4;
const LTP_ORDER: usize = 5;
const MAX_ORDER: usize = 16;
const MAX_LTP_SAMPLES: usize = 2 * MAX_INTERNAL_SAMPLES;

type Taps = [[i16; LTP_ORDER]; SUBFRAMES];
type Matrices = [[i32; LTP_ORDER * LTP_ORDER]; SUBFRAMES];

#[derive(Clone, Copy)]
#[repr(C)]
pub struct Settings {
    pub rate_khz: i32,
    pub complexity: i32,
    pub packet_size_ms: i32,
    pub packet_loss: i32,
    pub frames_in_packet: i32,
    pub first_frame: i32,
}

impl Settings {
    fn validate(self) -> usize {
        assert!(matches!(self.rate_khz, 8 | 12 | 16 | 24));
        assert!((0..=2).contains(&self.complexity));
        assert!((20..=100).contains(&self.packet_size_ms) && self.packet_size_ms % 20 == 0);
        assert!((0..=100).contains(&self.packet_loss));
        assert!((0..self.packet_size_ms / 20).contains(&self.frames_in_packet));
        assert!(matches!(self.first_frame, 0 | 1));
        20 * self.rate_khz as usize
    }
}

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct Input {
    pub gains_q16: [i32; SUBFRAMES],
    pub signal: i32,
    pub pitch_lags: [i32; SUBFRAMES],
    pub speech_activity_q8: i32,
    pub sparseness_q8: i32,
    pub current_snr_q7: i32,
    pub input_tilt_q15: i32,
    pub input_quality_q14: i32,
    pub coding_quality_q14: i32,
    pub quant_offset: i32,
}

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct History {
    pub previous_nlsf_q15: [i32; MAX_ORDER],
    pub previous_coding_gain_q7: i32,
    pub high_pass_gain_q7: i32,
}

#[derive(Debug, Default)]
#[repr(C)]
pub struct Prediction {
    pub ltp_q14: Taps,
    pub lpc_q12: [[i16; MAX_ORDER]; 2],
    pub coding_gain_q7: i32,
    pub periodicity_index: i32,
    pub ltp_indices: [i32; SUBFRAMES],
    pub scale_index: i32,
    pub scale_q14: i32,
    pub nlsf_indices: [i32; 10],
    pub interpolation_q2: i32,
    pub energies: [i32; SUBFRAMES],
    pub energy_q: [i32; SUBFRAMES],
}

#[derive(Debug, Default)]
#[repr(C)]
pub struct Gains {
    pub gains_q16: [i32; SUBFRAMES],
    pub gain_indices: [i32; SUBFRAMES],
    pub quant_offset: i32,
    pub lambda_q10: i32,
}

#[derive(Debug, Default)]
pub struct LtpAnalysis {
    pub taps_q14: Taps,
    pub weights: Matrices,
    pub coding_gain_q7: i32,
    pub shifts: [i32; SUBFRAMES],
}

unsafe extern "C" {
    fn silkr_oracle_pred_prepare(
        out: *mut Input,
        residual: *mut i16,
        pcm: *const i16,
        settings: *const Settings,
        bitrate: i32,
    ) -> i32;
    fn silkr_oracle_find_pred_coefs(
        out: *mut Prediction,
        history: *mut History,
        settings: *const Settings,
        bitrate: i32,
        input: *const Input,
        pcm: *const i16,
        residual: *const i16,
    ) -> i32;
    fn silkr_oracle_process_gains(
        out: *mut Gains,
        previous_index: *mut i32,
        settings: *const Settings,
        input: *const Input,
        prediction: *const Prediction,
    );
}

pub fn prepare(pcm: &[i16], residual: &mut [i16], bitrate: i32, settings: Settings) -> Input {
    let frame = settings.validate();
    assert_eq!(pcm.len(), 2 * frame + 5 * settings.rate_khz as usize);
    assert_eq!(residual.len(), 2 * frame + 2 * settings.rate_khz as usize);
    assert!((5000..=100000).contains(&bitrate));
    let mut out = Input::default();
    // SAFETY: PCM includes history and shaping lookahead, and residual covers the pitch window.
    let status = unsafe {
        silkr_oracle_pred_prepare(
            &mut out,
            residual.as_mut_ptr(),
            pcm.as_ptr(),
            &settings,
            bitrate,
        )
    };
    assert_eq!(status, 0, "SDK prediction setup failed");
    out
}

pub fn find_pred_coefs(
    pcm: &[i16],
    residual: &[i16],
    bitrate: i32,
    settings: Settings,
    input: &Input,
    history: &mut History,
) -> Prediction {
    let frame = settings.validate();
    assert_eq!(pcm.len(), 2 * frame);
    assert_eq!(residual.len(), 2 * frame);
    assert!((5000..=100000).contains(&bitrate));
    assert!(matches!(input.signal, 0 | 1));
    assert!(input.gains_q16.iter().all(|&gain| gain > 0));
    assert!((0..=256).contains(&input.speech_activity_q8));
    assert!((0..=256).contains(&input.sparseness_q8));
    if input.signal == 0 {
        check_lags(
            &input.pitch_lags,
            frame,
            if settings.rate_khz == 8 {
                10
            } else {
                MAX_ORDER
            },
        );
    }
    let mut scratch = PcmBuffer([0; MAX_LTP_SAMPLES + 1]);
    let residual = copy_residual(residual, &mut scratch);
    let mut out = Prediction::default();
    // SAFETY: Frame slices include the validated lag history and all output fields have SDK sizes.
    let status = unsafe {
        silkr_oracle_find_pred_coefs(
            &mut out,
            history,
            &settings,
            bitrate,
            input,
            pcm.as_ptr(),
            residual.as_ptr(),
        )
    };
    assert_eq!(status, 0, "SDK predictor configuration failed");
    out
}

pub fn process_gains(
    settings: Settings,
    input: &Input,
    prediction: &Prediction,
    previous_index: &mut i32,
) -> Gains {
    settings.validate();
    assert!(matches!(input.signal, 0 | 1) && matches!(input.quant_offset, 0 | 1));
    assert!(prediction.energy_q.iter().all(|q| (-31..=64).contains(q)));
    let mut out = Gains::default();
    // SAFETY: The signal and offset are valid ROM indices, shifts are in range, and arrays have SDK sizes.
    unsafe { silkr_oracle_process_gains(&mut out, previous_index, &settings, input, prediction) };
    out
}

fn check_lags(lags: &[i32; SUBFRAMES], frame: usize, history: usize) {
    let subframe = frame / SUBFRAMES;
    for (i, &lag) in lags.iter().enumerate() {
        assert!((2..=(frame + i * subframe - history - LTP_ORDER / 2) as i32).contains(&lag));
    }
}

fn copy_residual<'a>(
    input: &[i16],
    scratch: &'a mut PcmBuffer<{ MAX_LTP_SAMPLES + 1 }>,
) -> &'a [i16] {
    // Keep sample pairing identical to the caller's buffer in the SDK energy loop.
    let offset = usize::from(input.as_ptr().align_offset(4) != 0);
    let output = &mut scratch.0[offset..offset + input.len()];
    output.copy_from_slice(input);
    output
}
