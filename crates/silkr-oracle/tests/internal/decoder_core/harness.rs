use super::{InternalSampleRate, sdk};
use crate::codec::{define::*, params::SignalType};
use crate::decoder::{
    cng, plc,
    state::{DecoderControl, DecoderState, NlsfCodebooks},
    synthesis::decode_core,
};
use alloc::{vec, vec::Vec};

pub(super) struct Harness {
    pub(super) rust: DecoderState,
    pub(super) native: sdk::State,
}

impl Harness {
    pub(super) fn new() -> Self {
        let harness = Self {
            rust: DecoderState::default(),
            native: sdk::State::default(),
        };
        harness.compare_state("initialize");
        harness
    }

    pub(super) fn switch_rate(&mut self, rate: InternalSampleRate) {
        self.rust.set_sample_rate(rate);
        let config = sdk::set_sample_rate(&mut self.native, rate.hz() as i32 / 1000).unwrap();
        let (hp_a, hp_b) = self.rust.high_pass_coefficients();
        let stages = match self.rust.nlsf_codebooks() {
            NlsfCodebooks::Narrow(books) => books.map(|book| book.stage_count() as i32),
            NlsfCodebooks::Wide(books) => books.map(|book| book.stage_count() as i32),
        };
        assert_eq!(
            config.dimensions,
            [
                self.rust.frame_length() as i32,
                self.rust.subframe_length() as i32,
                self.rust.lpc_order() as i32,
                stages[0],
                stages[1],
            ]
        );
        assert_eq!(config.hp_a, *hp_a);
        assert_eq!(config.hp_b, *hp_b);
        self.compare_state("switch rate");
    }

    pub(super) fn parameters(&mut self, packet: &[u8]) -> (sdk::Control, [i32; MAX_FRAME_LENGTH]) {
        let (control, pulses) = sdk::parameters(&mut self.native, packet).unwrap();
        let rate = InternalSampleRate::try_from(self.native.rate_khz as u32 * 1000).unwrap();
        self.rust.set_sample_rate(rate);
        // Parameter reconstruction is staged for the frame integration session.
        self.rust.previous_nlsf_q15 = self.native.previous_nlsf_q15;
        self.rust.last_gain_index = self.native.last_gain_index;
        self.rust.vad = self.native.vad != 0;
        self.compare_state("inject decoded parameters");
        (control, pulses)
    }

    pub(super) fn advance(
        &mut self,
        control: &mut sdk::Control,
        pulses: Option<&[i32]>,
    ) -> Vec<i16> {
        let length = self.rust.frame_length();
        let mut actual = vec![0; length];
        let mut expected = actual.clone();
        let mut rust_control = to_rust_control(control);
        if let Some(pulses) = pulses {
            let pulses = &pulses[..length];
            decode_core(&mut self.rust, &mut rust_control, pulses, &mut actual).unwrap();
            self.run_native(control, sdk::Stage::Decode(pulses), &mut expected);
            self.compare_pcm(&actual, &expected, "decode core");
            self.compare_state("decode core");
            assert_eq!(rust_control, to_rust_control(control));

            plc::update(&mut self.rust, &rust_control);
            self.run_native(control, sdk::Stage::PlcUpdate, &mut expected);
            self.rust.loss_count = 0;
            self.native.loss_count = 0;
            self.rust.first_frame_after_reset = false;
            self.native.first_frame_after_reset = 0;
            self.compare_state("update PLC");
        } else {
            assert!(plc::conceal(&mut self.rust, &mut rust_control, &mut actual));
            self.run_native(control, sdk::Stage::PlcConceal, &mut expected);
            self.compare_pcm(&actual, &expected, "conceal loss");
            self.compare_state("conceal loss");
            assert_eq!(rust_control, to_rust_control(control));
        }

        self.rust.output_history[..length].copy_from_slice(&actual);
        self.native.output_history[..length].copy_from_slice(&expected);
        plc::glue_frames(&mut self.rust, &mut actual);
        self.run_native(control, sdk::Stage::PlcGlue, &mut expected);
        self.compare_pcm(&actual, &expected, "glue frames");
        self.compare_state("glue frames");

        assert!(cng::process(&mut self.rust, &rust_control, &mut actual));
        self.run_native(control, sdk::Stage::Cng, &mut expected);
        self.compare_pcm(&actual, &expected, "mix comfort noise");
        self.rust.previous_lag = rust_control.pitch_lags[NB_SUBFR - 1];
        self.native.previous_lag = control.pitch_lags[NB_SUBFR - 1];
        self.compare_state("mix comfort noise");
        actual
    }

    fn run_native(&mut self, control: &mut sdk::Control, stage: sdk::Stage<'_>, pcm: &mut [i16]) {
        assert!(sdk::run(&mut self.native, control, stage, pcm));
    }

    fn compare_pcm(&self, actual: &[i16], expected: &[i16], phase: &str) {
        if let Some(index) = actual
            .iter()
            .zip(expected)
            .position(|(left, right)| left != right)
        {
            assert_eq!(
                actual[index],
                expected[index],
                "{phase}, {:?}, sample {index}",
                self.rust.rate()
            );
        }
    }

    pub(super) fn compare_state(&self, phase: &str) {
        let state = &self.rust;
        let native = &self.native;
        macro_rules! fields {
            ($left:expr, $right:expr, $($field:ident),+ $(,)?) => {
                $(assert_eq!($left.$field, $right.$field, "{phase}, {}", stringify!($field));)+
            };
        }
        fields!(
            state,
            native,
            prev_inv_gain_q16,
            ltp_q16,
            lpc_q14,
            excitation_q10,
            residual_q10,
            output_history,
            previous_lag,
            last_gain_index,
            hp_state,
            previous_nlsf_q15
        );
        assert_eq!(state.rate_khz() as i32, native.rate_khz, "{phase}");
        assert_eq!(
            i32::from(state.first_frame_after_reset),
            native.first_frame_after_reset,
            "{phase}"
        );
        assert_eq!(i32::from(state.vad), native.vad, "{phase}");
        assert_eq!(state.loss_count as i32, native.loss_count, "{phase}");
        assert_eq!(
            state.previous_signal_type as i32, native.previous_signal_type,
            "{phase}"
        );
        fields!(
            state.plc,
            native.plc,
            pitch_lag_q8,
            ltp_q14,
            previous_lpc_q12,
            rand_seed,
            rand_scale_q14,
            concealed_energy,
            previous_ltp_scale_q14,
            previous_gains_q16
        );
        assert_eq!(
            i32::from(state.plc.last_frame_lost),
            native.plc.last_frame_lost,
            "{phase}"
        );
        assert_eq!(
            state.plc.concealed_energy_shift as i32, native.plc.concealed_energy_shift,
            "{phase}"
        );
        assert_eq!(rate_khz(state.plc.rate), native.plc.rate_khz, "{phase}");
        fields!(
            state.cng,
            native.cng,
            excitation_q10,
            smoothed_nlsf_q15,
            synthesis_q14,
            smoothed_gain_q16,
            rand_seed
        );
        assert_eq!(rate_khz(state.cng.rate), native.cng.rate_khz, "{phase}");
    }
}

fn rate_khz(rate: Option<InternalSampleRate>) -> i32 {
    rate.map_or(0, |rate| rate.hz() as i32 / 1000)
}

pub(super) fn to_rust_control(control: &sdk::Control) -> DecoderControl {
    DecoderControl {
        pitch_lags: control.pitch_lags,
        gains_q16: control.gains_q16,
        seed: control.seed,
        prediction_q12: control.prediction_q12,
        ltp_q14: control.ltp_q14,
        ltp_scale_q14: control.ltp_scale_q14,
        periodicity_index: control.periodicity_index as usize,
        rate_level_index: control.rate_level_index as usize,
        quant_offset: control.quant_offset != 0,
        signal_type: if control.signal_type == 0 {
            SignalType::Voiced
        } else {
            SignalType::Unvoiced
        },
        nlsf_interp_q2: control.nlsf_interp_q2 as usize,
    }
}
