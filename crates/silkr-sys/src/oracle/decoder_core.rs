//! SDK decoder synthesis and history snapshots for parity tests.

use core::mem::MaybeUninit;

use super::{MAX_INTERNAL_SAMPLES as FRAME, MAX_PACKET_BYTES as MAX_PACKET};

const SUBFRAMES: usize = 4;
const LPC_ORDER: usize = 16;
const LTP_ORDER: usize = 5;
const HP_ORDER: usize = 2;
const LBRR_DELAY: usize = 2;

// These layouts mirror the SDK structs and DecoderSnapshot in the C bridge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct State {
    pub prev_inv_gain_q16: i32,
    pub ltp_q16: [i32; 2 * FRAME],
    pub lpc_q14: [i32; FRAME / SUBFRAMES + LPC_ORDER],
    pub excitation_q10: [i32; FRAME],
    pub residual_q10: [i32; FRAME],
    pub output_history: [i16; 2 * FRAME],
    pub previous_lag: i32,
    pub last_gain_index: i32,
    pub hp_state: [i32; HP_ORDER],
    pub rate_khz: i32,
    pub previous_nlsf_q15: [i32; LPC_ORDER],
    pub first_frame_after_reset: i32,
    pub vad: i32,
    pub loss_count: i32,
    pub previous_signal_type: i32,
    pub plc: PlcState,
    pub cng: CngState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct PlcState {
    pub pitch_lag_q8: i32,
    pub ltp_q14: [i16; LTP_ORDER],
    pub previous_lpc_q12: [i16; LPC_ORDER],
    pub last_frame_lost: i32,
    pub rand_seed: i32,
    pub rand_scale_q14: i16,
    pub concealed_energy: i32,
    pub concealed_energy_shift: i32,
    pub previous_ltp_scale_q14: i16,
    pub previous_gains_q16: [i32; SUBFRAMES],
    pub rate_khz: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct CngState {
    pub excitation_q10: [i32; FRAME],
    pub smoothed_nlsf_q15: [i32; LPC_ORDER],
    pub synthesis_q14: [i32; LPC_ORDER],
    pub smoothed_gain_q16: i32,
    pub rand_seed: i32,
    pub rate_khz: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Control {
    pub pitch_lags: [i32; SUBFRAMES],
    pub gains_q16: [i32; SUBFRAMES],
    pub seed: i32,
    pub prediction_q12: [[i16; LPC_ORDER]; 2],
    pub ltp_q14: [[i16; LTP_ORDER]; SUBFRAMES],
    pub ltp_scale_q14: i32,
    pub periodicity_index: i32,
    pub rate_level_index: i32,
    pub quant_offset: i32,
    pub signal_type: i32,
    pub nlsf_interp_q2: i32,
}

#[derive(Debug, Default)]
pub struct RateConfig {
    pub dimensions: [i32; 5],
    pub hp_a: [i16; HP_ORDER],
    pub hp_b: [i16; HP_ORDER + 1],
}

pub enum Stage<'a> {
    Decode(&'a [i32]),
    PlcUpdate,
    PlcConceal,
    PlcGlue,
    Cng,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct LbrrSlot {
    pub payload: [u8; MAX_PACKET],
    pub bytes: i32,
    pub usage: i32,
}

unsafe extern "C" {
    fn silkr_decoder_core_init(state: *mut State);
    fn silkr_decoder_core_set_fs(
        state: *mut State,
        rate: i32,
        dimensions: *mut i32,
        hp_a: *mut i16,
        hp_b: *mut i16,
    ) -> i32;
    fn silkr_decoder_core_parameters(
        state: *mut State,
        control: *mut Control,
        packet: *const u8,
        length: i32,
        pulses: *mut i32,
    ) -> i32;
    fn silkr_decoder_core_run(
        state: *mut State,
        control: *mut Control,
        operation: i32,
        pulses: *const i32,
        pcm: *mut i16,
        length: i32,
    ) -> i32;
    fn silkr_decoder_core_lbrr_reset(slots: *mut LbrrSlot);
    fn silkr_decoder_core_inverse(denominator: i32, q: i32) -> i32;
    fn silkr_decoder_core_divide(numerator: i32, denominator: i32, q: i32) -> i32;
    fn silkr_decoder_core_sqrt(input: i32) -> i32;
}

impl Default for State {
    fn default() -> Self {
        let mut state = MaybeUninit::uninit();
        // SAFETY: The bridge initializes every field of the pointer-free snapshot.
        unsafe {
            silkr_decoder_core_init(state.as_mut_ptr());
            state.assume_init()
        }
    }
}

pub fn set_sample_rate(state: &mut State, rate_khz: i32) -> Option<RateConfig> {
    let mut config = RateConfig::default();
    // SAFETY: Output storage matches the bridge's fixed array lengths. It validates both rates.
    let status = unsafe {
        silkr_decoder_core_set_fs(
            state,
            rate_khz,
            config.dimensions.as_mut_ptr(),
            config.hp_a.as_mut_ptr(),
            config.hp_b.as_mut_ptr(),
        )
    };
    (status != 0).then_some(config)
}

pub fn parameters(state: &mut State, packet: &[u8]) -> Option<(Control, [i32; FRAME])> {
    if !(4..=MAX_PACKET).contains(&packet.len()) {
        return None;
    }
    let mut control = Control::default();
    let mut pulses = [0; FRAME];
    // SAFETY: The byte count matches the packet and the outputs cover a whole SDK frame.
    let status = unsafe {
        silkr_decoder_core_parameters(
            state,
            &mut control,
            packet.as_ptr(),
            packet.len() as i32,
            pulses.as_mut_ptr(),
        )
    };
    (status != 0).then_some((control, pulses))
}

pub fn run(state: &mut State, control: &mut Control, stage: Stage<'_>, pcm: &mut [i16]) -> bool {
    let (operation, pulses) = match stage {
        Stage::Decode(pulses) if pulses.len() == pcm.len() => (0, pulses.as_ptr()),
        Stage::Decode(_) => return false,
        Stage::PlcUpdate => (1, core::ptr::null()),
        Stage::PlcConceal => (2, core::ptr::null()),
        Stage::PlcGlue => (3, core::ptr::null()),
        Stage::Cng => (4, core::ptr::null()),
    };
    let Ok(length) = i32::try_from(pcm.len()) else {
        return false;
    };
    // SAFETY: C verifies rate, frame size, and stage-specific index bounds. The PCM
    // slice is writable for length samples, and only the decode stage reads pulses.
    unsafe {
        silkr_decoder_core_run(state, control, operation, pulses, pcm.as_mut_ptr(), length) != 0
    }
}

pub fn reset_lbrr(slots: &mut [LbrrSlot; LBRR_DELAY]) {
    // SAFETY: The slots have the SDK's layout and complete buffer capacity.
    unsafe { silkr_decoder_core_lbrr_reset(slots.as_mut_ptr()) }
}

pub fn inverse_q(denominator: i32, q: i32) -> i32 {
    assert!(denominator > 0 && (1..=46).contains(&q));
    // SAFETY: A positive denominator normalizes to a nonzero high halfword.
    unsafe { silkr_decoder_core_inverse(denominator, q) }
}

pub fn divide_q(numerator: i32, denominator: i32, q: i32) -> i32 {
    assert!(numerator > 0 && denominator > 0 && (0..=16).contains(&q));
    // SAFETY: Both inputs can be normalized, and q bounds the final left shift.
    unsafe { silkr_decoder_core_divide(numerator, denominator, q) }
}

pub fn sqrt_approx(input: i32) -> i32 {
    // SAFETY: The SDK approximation is defined for the entire signed word range.
    unsafe { silkr_decoder_core_sqrt(input) }
}
