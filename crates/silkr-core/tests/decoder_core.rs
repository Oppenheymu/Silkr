use silkr_core::{Complexity, InternalSampleRate, fixed};
use silkr_sys::oracle::{decoder_core as sdk, entropy};

#[path = "decoder_core/boundaries.rs"]
mod boundaries;

// Compile the private synthesis stages and their DSP dependencies.
#[expect(
    dead_code,
    reason = "frame parameter reconstruction is staged separately"
)]
#[path = "../src/codec/state.rs"]
mod codec_state;
#[path = "decoder_core"]
mod decoder {
    #[path = "../../src/decoder/cng.rs"]
    pub(crate) mod cng;
    #[path = "../../src/decoder/lbrr.rs"]
    pub(crate) mod lbrr;
    #[path = "../../src/decoder/plc.rs"]
    pub(crate) mod plc;
    #[path = "../../src/decoder/prediction.rs"]
    mod prediction;
    #[path = "../../src/decoder/state.rs"]
    pub(crate) mod state;
    #[path = "../../src/decoder/synthesis.rs"]
    pub(crate) mod synthesis;
}
#[expect(
    dead_code,
    reason = "the decoder tests use only the synthesis and LBRR limits"
)]
#[path = "../src/codec/define.rs"]
mod define;
#[expect(
    dead_code,
    reason = "the decoder uses only the prediction and energy DSP helpers"
)]
#[path = "../src/dsp/mod.rs"]
mod dsp;
#[path = "decoder_core/harness.rs"]
mod harness;
#[expect(
    dead_code,
    reason = "the decoder tests start after frame parameter reconstruction"
)]
#[path = "../src/lpc/mod.rs"]
mod lpc;
#[path = "../src/tables/lsf_cos.rs"]
mod lsf_cos;
#[expect(
    dead_code,
    reason = "resampling is tested independently of decoder synthesis"
)]
#[path = "../src/resampler/mod.rs"]
mod resampler;

mod codec {
    pub(crate) use crate::{codec_state as state, define};
}

mod tables {
    pub(crate) use crate::lsf_cos;
    pub(crate) use silkr_core::tables::{gain, misc, nlsf};
}

use decoder::{
    cng,
    lbrr::{self, LbrrSlot, LbrrUsage},
    plc,
    synthesis::{SynthesisError, decode_core},
};
use define::*;
use harness::{Harness, to_rust_control};

const RATES: [InternalSampleRate; 4] = [
    InternalSampleRate::Hz8000,
    InternalSampleRate::Hz12000,
    InternalSampleRate::Hz16000,
    InternalSampleRate::Hz24000,
];

fn random(seed: &mut i32) -> i32 {
    *seed = fixed::rand32(*seed);
    *seed
}

fn packet(rate: InternalSampleRate, voiced: bool, trial: usize, seed: &mut i32) -> Vec<u8> {
    let rate_khz = rate.hz() as i32 / 1000;
    let parameters = entropy::EncodeFrame {
        signal: i32::from(!voiced),
        offset: (trial % 2) as i32,
        gains: [36, 4, 10, 2],
        interp: (trial % 5) as i32,
        lag: if trial.is_multiple_of(2) {
            0
        } else {
            16 * rate_khz
        },
        contour: match rate {
            InternalSampleRate::Hz8000 => 10,
            InternalSampleRate::Hz12000 => 32,
            _ => 33,
        },
        ltp: [5, 2, 9, 1],
        scale: (trial % 3) as i32,
        seed: (trial % 4) as i32,
        vad: i32::from(voiced),
        ..entropy::EncodeFrame::default()
    };
    let pulses: Vec<i8> = (0..frame_length(rate))
        .map(|index| match index {
            0 => i8::MIN,
            1 => i8::MAX,
            _ => (random(seed) >> 28) as i8,
        })
        .collect();
    entropy::encode_parameters(rate_khz, &[parameters], &pulses).unwrap()
}

#[test]
fn normal_synthesis_matches_sdk_for_pcm_packets_and_seeded_input() {
    let mut seed = 0x41fc_b2e7;
    for rate in RATES {
        let mut h = Harness::new();
        h.switch_rate(rate);
        for trial in 0..8 {
            let input: Vec<_> = (0..frame_length(rate))
                .map(|index| match trial % 4 {
                    0 => 0,
                    1 => {
                        let phase =
                            core::f64::consts::TAU * 220.0 * index as f64 / f64::from(rate.hz());
                        (phase.sin() * 28000.0) as i16
                    }
                    2 => (random(&mut seed) >> 16) as i16,
                    _ if index % 2 == 0 => i16::MIN,
                    _ => i16::MAX,
                })
                .collect();
            let bytes = entropy::encode_pcm(rate.hz() as i32 / 1000, &input).unwrap();
            let (mut control, pulses) = h.parameters(&bytes);
            h.advance(&mut control, Some(&pulses));
        }
        // Replace the histories identically before stressing interpolation, lag,
        // gain changes, and history rewhitening at both LPC orders.
        h.rust.lpc_q14 = core::array::from_fn(|_| random(&mut seed));
        h.rust.ltp_q16 = core::array::from_fn(|_| random(&mut seed));
        h.rust.output_history = core::array::from_fn(|_| (random(&mut seed) >> 16) as i16);
        h.native.lpc_q14 = h.rust.lpc_q14;
        h.native.ltp_q16 = h.rust.ltp_q16;
        h.native.output_history = h.rust.output_history;
        for trial in 0..16 {
            let bytes = packet(rate, trial % 3 != 2, trial, &mut seed);
            let (mut control, pulses) = h.parameters(&bytes);
            if trial < 2 {
                control.gains_q16 = [0, 1, i32::MAX, 1 << 16];
            }
            if trial == 0 {
                let limit = (h.rust.frame_length() - h.rust.lpc_order() - LTP_ORDER / 2) as i32;
                control.pitch_lags = [limit, limit + 1, limit, limit + 1];
            }
            h.advance(&mut control, Some(&pulses));
        }
    }
}

#[test]
fn consecutive_losses_and_voiced_to_unvoiced_recovery_match_sdk() {
    let mut seed = 0x19bb_41d3;
    for rate in RATES {
        for voiced in [false, true] {
            let mut h = Harness::new();
            let (mut control, pulses) = h.parameters(&packet(rate, voiced, 1, &mut seed));
            h.advance(&mut control, Some(&pulses));
            let mut previous_scale = i16::MAX;
            let mut previous_harmonic = h.rust.plc.ltp_q14[LTP_ORDER / 2].abs();
            for loss in 1..=6 {
                let mut lost_control = sdk::Control::default();
                h.advance(&mut lost_control, None);
                assert_eq!(h.rust.loss_count, loss.min(PLC_ATTENUATION_STEPS));
                assert!((0..previous_scale).contains(&h.rust.plc.rand_scale_q14));
                previous_scale = h.rust.plc.rand_scale_q14;
                if voiced {
                    let harmonic = h.rust.plc.ltp_q14[LTP_ORDER / 2].abs();
                    assert!(harmonic < previous_harmonic);
                    previous_harmonic = harmonic;
                }
            }
            let (mut recovery, pulses) = h.parameters(&packet(rate, false, 0, &mut seed));
            let previous_lag = h.rust.previous_lag;
            h.advance(&mut recovery, Some(&pulses));
            if voiced {
                assert_eq!(
                    recovery.pitch_lags[..NB_SUBFR / 2],
                    [previous_lag; NB_SUBFR / 2]
                );
            }
            assert!(!h.rust.plc.last_frame_lost);
        }
    }
}

#[test]
fn silent_frames_train_comfort_noise_at_both_lpc_orders() {
    let mut seed = 0x12d9_a535;
    for rate in RATES {
        let length = frame_length(rate);
        let silence = entropy::encode_pcm(rate.hz() as i32 / 1000, &vec![0; length]).unwrap();
        let mut h = Harness::new();
        for _ in 0..5 {
            let (mut control, pulses) = h.parameters(&silence);
            assert!(!h.rust.vad);
            h.advance(&mut control, Some(&pulses));
            assert!(h.rust.cng.smoothed_gain_q16 > 0);
            assert_eq!(h.rust.cng.synthesis_q14, [0; MAX_LPC_ORDER]);
        }
        let (mut control, pulses) = h.parameters(&packet(rate, false, 0, &mut seed));
        h.advance(&mut control, Some(&pulses));
        let mut control = sdk::Control::default();
        h.advance(&mut control, None);
        assert!(h.rust.cng.synthesis_q14.iter().any(|&sample| sample != 0));
        let (mut control, pulses) = h.parameters(&silence);
        h.advance(&mut control, Some(&pulses));
        assert_eq!(h.rust.cng.synthesis_q14, [0; MAX_LPC_ORDER]);
    }
}

#[test]
fn rate_switches_reset_only_sdk_history_and_reselect_filters() {
    let mut h = Harness::new();
    let mut seed = 0x17c4_7f1b;
    h.rust.hp_state = [i32::MIN, i32::MAX];
    h.native.hp_state = h.rust.hp_state;
    for from in RATES {
        for to in RATES {
            let (mut control, pulses) = h.parameters(&packet(from, true, 3, &mut seed));
            h.advance(&mut control, Some(&pulses));
            h.switch_rate(to);
            assert_eq!(h.rust.first_frame_after_reset, from != to);
            let (mut control, pulses) = h.parameters(&packet(to, true, 2, &mut seed));
            assert_eq!(control.nlsf_interp_q2, if from == to { 2 } else { 4 });
            h.advance(&mut control, Some(&pulses));
        }
    }
}

#[test]
fn decoder_rejects_invalid_spans_and_can_conceal_before_the_first_frame() {
    let mut h = Harness::new();
    let length = h.rust.frame_length();
    let mut pcm = vec![0; length];
    let mut control = to_rust_control(&sdk::Control::default());
    assert_eq!(
        decode_core(&mut h.rust, &mut control, &[], &mut pcm),
        Err(SynthesisError::FrameLength)
    );
    assert_eq!(
        decode_core(&mut h.rust, &mut control, &vec![0; length], &mut pcm),
        Err(SynthesisError::PitchLag)
    );
    assert!(!plc::conceal(&mut h.rust, &mut control, &mut []));
    assert!(!cng::process(&mut h.rust, &control, &mut []));
    h.compare_state("rejected input");
    // At 24 kHz the SDK would read an unused tap outside its LTP array.
    for _ in 0..3 {
        assert!(plc::conceal(&mut h.rust, &mut control, &mut pcm));
        plc::glue_frames(&mut h.rust, &mut pcm);
        assert!(cng::process(&mut h.rust, &control, &mut pcm));
        assert!(pcm.iter().all(|&sample| sample == 0));
    }
}

#[test]
fn lbrr_reset_clears_usage_and_preserves_each_payload() {
    let mut seed = 0x61da_57ae;
    let mut slots = [LbrrUsage::NextPacket, LbrrUsage::TwoPacketsLater].map(|usage| LbrrSlot {
        payload: core::array::from_fn(|_| (random(&mut seed) >> 24) as u8),
        bytes: if usage == LbrrUsage::NextPacket {
            0
        } else {
            MAX_PACKET_BYTES
        },
        usage,
    });
    let mut native = slots.each_ref().map(|slot| sdk::LbrrSlot {
        payload: slot.payload,
        bytes: slot.bytes as i32,
        usage: if slot.usage == LbrrUsage::NextPacket {
            1
        } else {
            2
        },
    });
    for _ in 0..2 {
        lbrr::reset(&mut slots);
        sdk::reset_lbrr(&mut native);
        for (actual, expected) in slots.iter().zip(&native) {
            assert_eq!(actual.payload, expected.payload);
            assert_eq!(actual.bytes as i32, expected.bytes);
            assert_eq!(actual.usage, LbrrUsage::None);
            assert_eq!(expected.usage, 0);
        }
    }
}
