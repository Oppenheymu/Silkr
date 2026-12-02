//! Decoder configuration, synthesis history, and frame controls.

// Derived from the Skype SILK SDK 1.0.9 fixed-point implementation.
// Copyright (c) 2006-2012, Skype Limited. See NOTICE for license terms.

use crate::InternalSampleRate;
use crate::codec::{
    define::*,
    state::{FrameTermination, SignalType},
};
use crate::resampler::Resampler;
use crate::tables::{
    misc,
    nlsf::{CB0_10, CB0_16, CB1_10, CB1_16, Codebook},
};

pub(crate) enum NlsfCodebooks {
    Narrow([&'static Codebook<MIN_LPC_ORDER>; SIGNAL_TYPE_COUNT]),
    Wide([&'static Codebook<MAX_LPC_ORDER>; SIGNAL_TYPE_COUNT]),
}

pub(crate) struct DecoderState {
    pub(crate) prev_inv_gain_q16: i32,
    pub(crate) ltp_q16: [i32; DEC_LTP_HISTORY_LENGTH],
    pub(crate) lpc_q14: [i32; DEC_LPC_HISTORY_LENGTH],
    pub(crate) excitation_q10: [i32; MAX_FRAME_LENGTH],
    pub(crate) residual_q10: [i32; MAX_FRAME_LENGTH],
    pub(crate) output_history: [i16; DEC_LTP_HISTORY_LENGTH],
    pub(crate) previous_lag: i32,
    pub(crate) last_gain_index: i32,
    pub(crate) last_gain_index_enhancement: i32,
    pub(crate) hp_state: [i32; DEC_HP_ORDER],
    rate: InternalSampleRate,
    pub(crate) previous_api_sample_rate: u32,
    pub(crate) previous_nlsf_q15: [i32; MAX_LPC_ORDER],
    pub(crate) first_frame_after_reset: bool,

    // The borrowed range coder and previous type/offset are held by the
    // packet's ParameterDecoder. The signal history can outlive that payload.
    pub(crate) bytes_left: usize,
    pub(crate) frames_decoded: usize,
    pub(crate) frames_in_packet: usize,
    pub(crate) more_internal_frames: bool,
    pub(crate) frame_termination: FrameTermination,
    pub(crate) resampler: Option<Resampler>,
    pub(crate) vad: bool,
    pub(crate) no_fec_count: usize,
    pub(crate) inband_fec_offset: usize,

    pub(crate) cng: CngState,
    pub(crate) loss_count: usize,
    pub(crate) previous_signal_type: SignalType,
    pub(crate) plc: PlcState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DecoderControl {
    pub(crate) pitch_lags: [i32; NB_SUBFR],
    pub(crate) gains_q16: [i32; NB_SUBFR],
    pub(crate) seed: i32,
    pub(crate) prediction_q12: [[i16; MAX_LPC_ORDER]; LPC_COEFFICIENT_SETS],
    pub(crate) ltp_q14: [[i16; LTP_ORDER]; NB_SUBFR],
    pub(crate) ltp_scale_q14: i32,
    pub(crate) periodicity_index: usize,
    pub(crate) rate_level_index: usize,
    pub(crate) quant_offset: bool,
    pub(crate) signal_type: SignalType,
    pub(crate) nlsf_interp_q2: usize,
}

#[derive(Default)]
pub(crate) struct PlcState {
    pub(crate) pitch_lag_q8: i32,
    pub(crate) ltp_q14: [i16; LTP_ORDER],
    pub(crate) previous_lpc_q12: [i16; MAX_LPC_ORDER],
    pub(crate) last_frame_lost: bool,
    pub(crate) rand_seed: i32,
    pub(crate) rand_scale_q14: i16,
    pub(crate) concealed_energy: i32,
    pub(crate) concealed_energy_shift: u32,
    pub(crate) previous_ltp_scale_q14: i16,
    pub(crate) previous_gains_q16: [i32; NB_SUBFR],
    pub(crate) rate: Option<InternalSampleRate>,
}

pub(crate) struct CngState {
    pub(crate) excitation_q10: [i32; MAX_FRAME_LENGTH],
    pub(crate) smoothed_nlsf_q15: [i32; MAX_LPC_ORDER],
    pub(crate) synthesis_q14: [i32; MAX_LPC_ORDER],
    pub(crate) smoothed_gain_q16: i32,
    pub(crate) rand_seed: i32,
    pub(crate) rate: Option<InternalSampleRate>,
}

impl Default for DecoderState {
    fn default() -> Self {
        let mut state = Self {
            prev_inv_gain_q16: 1 << 16,
            ltp_q16: [0; DEC_LTP_HISTORY_LENGTH],
            lpc_q14: [0; DEC_LPC_HISTORY_LENGTH],
            excitation_q10: [0; MAX_FRAME_LENGTH],
            residual_q10: [0; MAX_FRAME_LENGTH],
            output_history: [0; DEC_LTP_HISTORY_LENGTH],
            previous_lag: 100,
            last_gain_index: 1,
            last_gain_index_enhancement: 0,
            hp_state: [0; DEC_HP_ORDER],
            rate: InternalSampleRate::Hz24000,
            previous_api_sample_rate: 0,
            previous_nlsf_q15: [0; MAX_LPC_ORDER],
            first_frame_after_reset: true,
            bytes_left: 0,
            frames_decoded: 0,
            frames_in_packet: 0,
            more_internal_frames: false,
            frame_termination: FrameTermination::Last,
            resampler: None,
            vad: false,
            no_fec_count: 0,
            inband_fec_offset: 0,
            cng: CngState {
                excitation_q10: [0; MAX_FRAME_LENGTH],
                smoothed_nlsf_q15: [0; MAX_LPC_ORDER],
                synthesis_q14: [0; MAX_LPC_ORDER],
                smoothed_gain_q16: 0,
                rand_seed: 0,
                rate: None,
            },
            loss_count: 0,
            previous_signal_type: SignalType::Voiced,
            plc: PlcState::default(),
        };
        let order = state.lpc_order();
        state.cng.reset(order);
        let frame = state.frame_length();
        state.plc.reset(frame);
        state
    }
}

impl DecoderState {
    pub(crate) fn set_sample_rate(&mut self, rate: InternalSampleRate) {
        if self.rate != rate {
            self.rate = rate;
            self.lpc_q14[..MAX_LPC_ORDER].fill(0);
            self.output_history[..MAX_FRAME_LENGTH].fill(0);
            self.previous_nlsf_q15.fill(0);
            self.previous_lag = 100;
            self.last_gain_index = 1;
            self.previous_signal_type = SignalType::Voiced;
            self.first_frame_after_reset = true;
        }
    }

    pub(crate) fn rate(&self) -> InternalSampleRate {
        self.rate
    }

    pub(crate) fn rate_khz(&self) -> usize {
        self.rate.hz() as usize / 1000
    }

    pub(crate) fn frame_length(&self) -> usize {
        frame_length(self.rate)
    }

    pub(crate) fn subframe_length(&self) -> usize {
        self.frame_length() / NB_SUBFR
    }

    pub(crate) fn lpc_order(&self) -> usize {
        if self.rate == InternalSampleRate::Hz8000 {
            MIN_LPC_ORDER
        } else {
            MAX_LPC_ORDER
        }
    }

    pub(crate) fn nlsf_codebooks(&self) -> NlsfCodebooks {
        if self.rate == InternalSampleRate::Hz8000 {
            NlsfCodebooks::Narrow([&CB0_10, &CB1_10])
        } else {
            NlsfCodebooks::Wide([&CB0_16, &CB1_16])
        }
    }

    pub(crate) fn high_pass_coefficients(
        &self,
    ) -> (
        &'static [i16; DEC_HP_ORDER],
        &'static [i16; DEC_HP_ORDER + 1],
    ) {
        match self.rate {
            InternalSampleRate::Hz8000 => (&misc::DEC_A_HP_8, &misc::DEC_B_HP_8),
            InternalSampleRate::Hz12000 => (&misc::DEC_A_HP_12, &misc::DEC_B_HP_12),
            InternalSampleRate::Hz16000 => (&misc::DEC_A_HP_16, &misc::DEC_B_HP_16),
            InternalSampleRate::Hz24000 => (&misc::DEC_A_HP_24, &misc::DEC_B_HP_24),
        }
    }
}
