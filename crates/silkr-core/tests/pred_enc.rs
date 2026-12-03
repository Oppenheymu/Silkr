use silkr_core::{Complexity, InternalSampleRate, fixed};
use silkr_sys::oracle::pred_enc as sdk;

#[expect(
    dead_code,
    reason = "prediction consumes a subset of shared codec state"
)]
#[path = "../src/codec/mod.rs"]
mod codec;
#[expect(
    dead_code,
    reason = "prediction consumes a subset of the shared DSP stages"
)]
#[path = "../src/dsp/mod.rs"]
mod dsp;
#[expect(
    dead_code,
    reason = "prediction consumes a subset of the shared LPC stages"
)]
#[path = "../src/lpc/mod.rs"]
mod lpc;
#[path = "../src/encoder/pred/mod.rs"]
mod pred;
#[path = "pred_enc/stages.rs"]
mod stages;
#[path = "../src/tables"]
mod tables {
    pub(crate) mod lsf_cos;
    pub(crate) use silkr_core::tables::{gain, ltp, misc, nlsf};
}

use codec::{
    define::{NB_SUBFR, frame_length},
    state::SignalType,
};
use pred::{gains, pred_coefs};

const RATES: [(InternalSampleRate, [i32; 3]); 4] = [
    (InternalSampleRate::Hz8000, [6000, 11000, 20000]),
    (InternalSampleRate::Hz12000, [10000, 16000, 27000]),
    (InternalSampleRate::Hz16000, [14000, 24000, 38000]),
    (InternalSampleRate::Hz24000, [25000, 38000, 64000]),
];
const COMPLEXITIES: [Complexity; 3] = [Complexity::Low, Complexity::Medium, Complexity::High];

#[repr(align(4))]
struct Pcm<const N: usize>([i16; N]);

fn noise(seed: i32) -> impl Iterator<Item = i16> {
    core::iter::successors(Some(seed), |&word| Some(fixed::rand32(word)))
        .skip(1)
        .map(|word| (word >> 16) as i16)
}

#[test]
fn real_pcm_matches_prediction_and_gains_across_bitrates_and_complexities() {
    let mut signal_types = [false; 2];
    let mut periods = [false; 3];
    let mut interpolation = false;
    for (rate, bitrates) in RATES {
        let frame = frame_length(rate);
        let khz = rate.hz() as usize / 1000;
        for (complexity_index, complexity) in COMPLEXITIES.into_iter().enumerate() {
            let mut previous_snr = 0;
            for bitrate in bitrates {
                let mut history = pred_coefs::History::default();
                let mut reference_history = sdk::History::default();
                let mut previous_gain = 1;
                let mut reference_gain = 1;
                for case in 0..12 {
                    let settings = sdk::Settings {
                        rate_khz: khz as i32,
                        complexity: complexity_index as i32,
                        packet_size_ms: 60,
                        packet_loss: [0, 1, 5, 12, 100][case % 5],
                        frames_in_packet: (case % 3) as i32,
                        first_frame: i32::from(case == 0),
                    };
                    let pcm = frame_pcm(frame, khz, case);
                    let mut pitch = Pcm([0; 2 * 480 + 48]);
                    let input =
                        sdk::prepare(&pcm, &mut pitch.0[..2 * frame + 2 * khz], bitrate, settings);
                    if case == 0 {
                        assert!(input.current_snr_q7 > previous_snr, "{rate:?}, {bitrate}");
                        previous_snr = input.current_snr_q7;
                    }
                    let signal = if input.signal == 0 {
                        SignalType::Voiced
                    } else {
                        SignalType::Unvoiced
                    };
                    signal_types[signal as usize] = true;
                    let pitch_lags = (signal == SignalType::Voiced)
                        .then(|| input.pitch_lags.map(|lag| lag as usize));
                    let reference = sdk::find_pred_coefs(
                        &pcm[..2 * frame],
                        &pitch.0[..2 * frame],
                        bitrate,
                        settings,
                        &input,
                        &mut reference_history,
                    );
                    let label = (rate, complexity, bitrate, case, signal);
                    let actual = pred_coefs::find_pred_coefs(
                        &pcm[..2 * frame],
                        &pitch.0[..2 * frame],
                        pitch_lags,
                        input.gains_q16,
                        pred_coefs::Settings {
                            rate,
                            complexity,
                            first_frame_after_reset: case == 0,
                            conditional: settings.frames_in_packet != 0,
                            packet_loss: settings.packet_loss as usize,
                            packet_size_ms: settings.packet_size_ms as usize,
                            speech_activity_q8: input.speech_activity_q8,
                            sparseness_q8: input.sparseness_q8,
                        },
                        &mut history,
                    );
                    assert_eq!(actual.ltp_q14, reference.ltp_q14, "{label:?}");
                    if let Some(voiced) = actual.voiced {
                        periods[voiced.periodicity_index] = true;
                    }
                    assert_eq!(actual.coding_gain_q7, reference.coding_gain_q7, "{label:?}");
                    assert_eq!(
                        actual.voiced,
                        pitch_lags.map(|_| pred_coefs::VoicedPrediction {
                            periodicity_index: reference.periodicity_index as usize,
                            ltp_indices: reference.ltp_indices.map(|index| index as usize),
                            scale_index: reference.scale_index as usize,
                            scale_q14: reference.scale_q14 as i16,
                        }),
                        "{label:?}"
                    );
                    assert_eq!(actual.lpc_q12, reference.lpc_q12, "{label:?}");
                    assert_eq!(
                        actual.nlsf_indices,
                        reference.nlsf_indices.map(|index| index as usize),
                        "{label:?}"
                    );
                    assert_eq!(
                        actual.interpolation_q2, reference.interpolation_q2 as usize,
                        "{label:?}"
                    );
                    interpolation |= actual.interpolation_q2 < 4;
                    assert_eq!(actual.energies.values, reference.energies, "{label:?}");
                    assert_eq!(actual.energies.q, reference.energy_q, "{label:?}");
                    assert_eq!(
                        history.previous_nlsf_q15, reference_history.previous_nlsf_q15,
                        "{label:?}"
                    );
                    assert_eq!(
                        history.ltp_scale.previous_coding_gain_q7,
                        reference_history.previous_coding_gain_q7,
                        "{label:?}"
                    );
                    assert_eq!(
                        history.ltp_scale.high_pass_gain_q7, reference_history.high_pass_gain_q7,
                        "{label:?}"
                    );

                    let expected_gains =
                        sdk::process_gains(settings, &input, &reference, &mut reference_gain);
                    let actual_gains = gains::process(
                        input.gains_q16,
                        actual.energies,
                        frame / NB_SUBFR,
                        &mut previous_gain,
                        input.quant_offset != 0,
                        gain_settings(settings, &input, signal, actual.coding_gain_q7),
                    );
                    compare_gains(actual_gains, expected_gains, label);
                    assert_eq!(previous_gain, reference_gain, "{label:?}");
                }
            }
        }
    }
    assert_eq!(signal_types, [true, true]);
    assert_eq!(periods, [true; 3]);
    assert!(interpolation);
}

fn frame_pcm(frame: usize, khz: usize, case: usize) -> Vec<i16> {
    let mut random = noise(0x0ce9_37ba);
    (0..2 * frame + 5 * khz)
        .map(|i| {
            let angle = core::f64::consts::TAU * i as f64 * 143.0 / (khz * 1000) as f64;
            let tone = angle.sin() + 0.23 * (2.0 * angle).sin() + 0.16 * (3.0 * angle).sin();
            match case {
                0 => (14000.0 * tone) as i16,
                1 => (if i < frame { 14000.0 } else { 23000.0 } * tone) as i16,
                2 => random.next().unwrap() >> 2,
                3 => 0,
                4 => (43000.0 * tone) as i16,
                5 => {
                    if i < frame + frame / 2 {
                        0
                    } else {
                        (12000.0 * tone) as i16
                    }
                }
                _ => {
                    let frequency = if i < frame + frame / 2 {
                        180.0
                    } else {
                        250.0 + 130.0 * case as f64
                    };
                    let phase = core::f64::consts::TAU * i as f64 * frequency / (khz * 1000) as f64;
                    ((18000.0 * phase.sin() + 2500.0 * (3.0 * phase).sin()) as i16)
                        .saturating_add(random.next().unwrap() >> 6)
                }
            }
        })
        .collect()
}

fn gain_settings(
    settings: sdk::Settings,
    input: &sdk::Input,
    signal: SignalType,
    coding_gain_q7: i32,
) -> gains::Settings {
    gains::Settings {
        signal,
        coding_gain_q7,
        current_snr_q7: input.current_snr_q7,
        input_tilt_q15: input.input_tilt_q15,
        speech_activity_q8: input.speech_activity_q8,
        input_quality_q14: input.input_quality_q14,
        coding_quality_q14: input.coding_quality_q14,
        delayed_decision_states: 1 << settings.complexity,
        conditional: settings.frames_in_packet != 0,
    }
}

fn compare_gains(actual: gains::Gains, expected: sdk::Gains, label: impl core::fmt::Debug) {
    assert_eq!(actual.values_q16, expected.gains_q16, "{label:?}");
    assert_eq!(
        actual.indices,
        expected.gain_indices.map(|index| index as usize),
        "{label:?}"
    );
    assert_eq!(actual.quant_offset, expected.quant_offset != 0, "{label:?}");
    assert_eq!(actual.lambda_q10, expected.lambda_q10, "{label:?}");
}
