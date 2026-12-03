//! Reference calls for the standard and delayed decision noise shaping quantizers.

use super::MAX_INTERNAL_SAMPLES;

const SUBFRAMES: usize = 4;
const LTP_ORDER: usize = 5;
const MAX_LPC_ORDER: usize = 16;
const LTP_HISTORY_LENGTH: usize = 2 * MAX_INTERNAL_SAMPLES;
const LPC_BUFFER_LENGTH: usize = MAX_INTERNAL_SAMPLES / SUBFRAMES + 32;

/// Mirrors the SDK's quantizer state, including scratch samples retained in it.
#[derive(Debug)]
#[repr(C)]
pub struct State {
    pub reconstructed: [i16; LTP_HISTORY_LENGTH],
    pub ltp_shaping_q10: [i32; LTP_HISTORY_LENGTH],
    pub lpc_q14: [i32; LPC_BUFFER_LENGTH],
    pub ar_q14: [i32; MAX_LPC_ORDER],
    pub lf_ar_q12: i32,
    pub previous_lag: i32,
    pub ltp_index: i32,
    pub shaping_index: i32,
    pub seed: i32,
    pub previous_inverse_gain_q16: i32,
    pub rewhitened: i32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            reconstructed: [0; LTP_HISTORY_LENGTH],
            ltp_shaping_q10: [0; LTP_HISTORY_LENGTH],
            lpc_q14: [0; LPC_BUFFER_LENGTH],
            ar_q14: [0; MAX_LPC_ORDER],
            lf_ar_q12: 0,
            previous_lag: 0,
            ltp_index: 0,
            shaping_index: 0,
            seed: 0,
            previous_inverse_gain_q16: 1 << 16,
            rewhitened: 0,
        }
    }
}

#[derive(Clone, Debug, Default)]
#[repr(C)]
pub struct Control {
    pub signal: i32,
    pub seed: i32,
    pub quant_offset: i32,
    pub nlsf_interp_q2: i32,
    pub pitch_lags: [i32; SUBFRAMES],
    pub prediction_order: i32,
    pub shaping_order: i32,
    pub prediction_q12: [[i16; MAX_LPC_ORDER]; 2],
    pub ltp_q14: [[i16; LTP_ORDER]; SUBFRAMES],
    pub ar_q13: [[i16; MAX_LPC_ORDER]; SUBFRAMES],
    pub harmonic_gain_q14: [i32; SUBFRAMES],
    pub tilt_q14: [i32; SUBFRAMES],
    pub lf_shaping_q14: [i32; SUBFRAMES],
    pub gains_q16: [i32; SUBFRAMES],
    pub lambda_q10: i32,
    pub ltp_scale_q14: i32,
}

unsafe extern "C" {
    fn silkr_oracle_nsq_run(
        state: *mut State,
        control: *const Control,
        weighted: *const i16,
        pulses: *mut i8,
        frame: i32,
    );
    fn silkr_oracle_nsq_del_dec(
        state: *mut State,
        control: *const Control,
        weighted: *const i16,
        pulses: *mut i8,
        frame: i32,
        paths: i32,
        warping_q16: i32,
    ) -> i32;
}

/// Quantizes one 20 ms frame at a SILK internal rate and mutates the SDK state.
pub fn run(state: &mut State, control: &Control, weighted: &[i16], pulses: &mut [i8]) {
    let frame = validate(state, control, weighted.len(), pulses.len());
    // SAFETY: The frame, even filter orders, and guarded lags bound all sample
    // accesses. State matches SKP_Silk_nsq_state, and Control matches the bridge
    // record, with each LPC row starting at a four-byte-aligned address.
    unsafe {
        silkr_oracle_nsq_run(
            state,
            control,
            weighted.as_ptr(),
            pulses.as_mut_ptr(),
            frame,
        )
    };
}

/// Quantizes one frame with delayed decisions and returns the winning initial seed.
pub fn nsq_del_dec(
    state: &mut State,
    control: &Control,
    weighted: &[i16],
    pulses: &mut [i8],
    paths: usize,
    warping_q16: i32,
) -> i32 {
    let frame = validate(state, control, weighted.len(), pulses.len());
    assert!((1..=4).contains(&paths));
    assert!((0..=i32::from(i16::MAX)).contains(&warping_q16));
    assert!((0..=3).contains(&control.seed));
    if control.signal != 0 && state.previous_lag != 0 {
        assert!(state.previous_lag > (LTP_ORDER / 2) as i32);
    }
    // SAFETY: The shared checks bound the frame buffers and LPC/LTP reads.
    // The path count fits the SDK's stack arrays and every active shaping lag
    // leaves a nonnegative decision delay, including the carried unvoiced lag.
    unsafe {
        silkr_oracle_nsq_del_dec(
            state,
            control,
            weighted.as_ptr(),
            pulses.as_mut_ptr(),
            frame,
            paths as i32,
            warping_q16,
        )
    }
}

fn validate(state: &State, control: &Control, frame: usize, pulses: usize) -> i32 {
    assert!(matches!(frame, 160 | 240 | 320 | 480));
    assert_eq!(pulses, frame);
    assert_eq!(control.prediction_order, if frame == 160 { 10 } else { 16 });
    assert!((2..=MAX_LPC_ORDER as i32).contains(&control.shaping_order));
    assert_eq!(control.shaping_order % 2, 0);
    assert!(matches!(control.signal, 0 | 1));
    assert!(matches!(control.quant_offset, 0 | 1));
    assert!((0..=4).contains(&control.nlsf_interp_q2));
    assert!((1..=1 << 16).contains(&state.previous_inverse_gain_q16));

    let frame = frame as i32;
    let half_taps = (LTP_ORDER / 2) as i32;
    assert!(state.previous_lag == 0 || (2..frame).contains(&state.previous_lag));
    let voiced = control.signal == 0;
    let minimum = if voiced { half_taps + 1 } else { 2 };
    let maximum = frame - control.prediction_order - half_taps;
    let mut lag_at_rewhitening = 0;
    let mut start_at_rewhitening = 0;
    for (index, &lag) in control.pitch_lags.iter().enumerate() {
        assert!((!voiced && lag == 0) || (minimum..=maximum).contains(&lag));
        if voiced {
            let start = index as i32 * (frame / SUBFRAMES as i32);
            if index == 0 || (index == SUBFRAMES / 2 && control.nlsf_interp_q2 < 4) {
                lag_at_rewhitening = lag;
                start_at_rewhitening = start;
            }
            // Prediction history starts at the last rewhitened span. Each
            // subsequent subframe can also read the samples written since then.
            assert!(lag <= lag_at_rewhitening + start - start_at_rewhitening);
        }
    }
    assert!(control.gains_q16.iter().all(|&gain| gain >= 0));
    assert!(
        control
            .harmonic_gain_q14
            .iter()
            .all(|&gain| (0..=65535).contains(&gain))
    );
    assert!((0..=2048).contains(&control.lambda_q10));
    assert!((0..=1 << 14).contains(&control.ltp_scale_q14));

    frame
}
