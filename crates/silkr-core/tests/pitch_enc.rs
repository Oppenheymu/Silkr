use silkr_core::{Complexity, InternalSampleRate, fixed};
use silkr_sys::oracle::pitch_enc as sdk;

#[expect(dead_code, reason = "pitch analysis uses a subset of codec state")]
#[path = "../src/codec/mod.rs"]
mod codec;
#[expect(dead_code, reason = "pitch analysis uses a subset of the DSP helpers")]
#[path = "../src/dsp/mod.rs"]
mod dsp;
#[path = "../src/pitch/encode.rs"]
mod encode;
#[path = "../src/lpc"]
mod lpc {
    #[expect(dead_code, reason = "pitch analysis uses only Q12 bandwidth expansion")]
    pub(crate) mod bandwidth;
    #[expect(dead_code, reason = "pitch analysis uses only Q15 Schur and step-up")]
    pub(crate) mod reflection;
}
#[expect(dead_code, reason = "pitch analysis uses only standalone decimators")]
#[path = "../src/resampler/mod.rs"]
mod resampler;
#[path = "../src/tables"]
mod tables {
    pub(crate) mod pitch_est;
}
#[path = "pitch_enc/pcm.rs"]
mod fixtures;

use codec::{define::frame_length, state::SignalType};
use dsp::sine_window::{Slope, apply};
use encode::{
    Estimate, History, Settings,
    analysis::{Search, estimate, scaling_shift},
    find_pitch_lags,
};
use fixtures::{noise, pcm};
use tables::pitch_est::{LAGS_STAGE2, LAGS_STAGE3, STAGE3_OFFSETS, STAGE3_RANGES, STAGE3_SIZES};

const RATES: [InternalSampleRate; 4] = [
    InternalSampleRate::Hz8000,
    InternalSampleRate::Hz12000,
    InternalSampleRate::Hz16000,
    InternalSampleRate::Hz24000,
];
const COMPLEXITIES: [Complexity; 3] = [Complexity::Low, Complexity::Medium, Complexity::High];

#[test]
fn pitch_rom_matches_every_sdk_entry() {
    let reference = sdk::tables();
    assert_eq!(LAGS_STAGE2, reference.stage2);
    assert_eq!(LAGS_STAGE3, reference.stage3);
    assert_eq!(
        STAGE3_OFFSETS,
        reference.offsets.map(|value| value as usize)
    );
    assert_eq!(STAGE3_SIZES, reference.sizes.map(|value| value as usize));
    assert_eq!(STAGE3_RANGES, reference.ranges);
}

#[test]
fn sine_windows_match_at_every_length_and_pcm_extreme() {
    let mut random = noise(0x4cd2_785b);
    for length in (16..=120).step_by(4) {
        let input: Vec<_> = random.by_ref().take(length).collect();
        let extrema: Vec<_> = [i16::MIN, i16::MAX, -1, 0]
            .into_iter()
            .cycle()
            .take(length)
            .collect();
        for signal in [&input, &extrema] {
            for (slope, rising) in [(Slope::Rising, true), (Slope::Falling, false)] {
                let mut rust = vec![0; length];
                let mut reference = vec![0; length];
                apply(&mut rust, signal, slope);
                sdk::apply_sine_window(&mut reference, signal, rising);
                assert_eq!(rust, reference, "length {length}, rising {rising}");
            }
        }
    }
}

#[test]
fn scaling_matches_across_square_and_window_bit_boundaries() {
    let mut random = noise(0x6941_3c2d);
    let mut pcm: Vec<_> = random.by_ref().take(960).collect();
    for peak in [
        i16::MIN,
        i16::MAX,
        32766,
        16384,
        -16383,
        8192,
        127,
        -128,
        1,
        0,
    ] {
        pcm.fill(0);
        pcm[959] = peak;
        for sum_length in [1, 31, 32, 33, 40, 60, 63, 64, 65, 80, 120, 128] {
            assert_eq!(
                scaling_shift(&pcm, sum_length),
                sdk::scaling_shift(&pcm, sum_length)
            );
        }
    }
    for shift in 0..16 {
        for sample in &mut pcm {
            *sample = random.next().unwrap() >> shift;
        }
        assert_eq!(scaling_shift(&pcm, 120), sdk::scaling_shift(&pcm, 120));
    }
}

#[test]
fn pitch_search_matches_all_rates_and_complexities() {
    let mut random = noise(0x6b09_a34e);
    for rate in RATES {
        let rate_khz = (rate.hz() / 1000) as i32;
        let frame = frame_length(rate);
        for complexity in COMPLEXITIES {
            let mut voiced = [false; 4];
            for trial in 0..64 {
                let kind = trial % voiced.len();
                let input = pcm(2 * frame, kind, trial / 4, rate, &mut random);
                let history = History {
                    previous_lag: [0, 2 * rate_khz, 100, 18 * rate_khz][(trial / 4) % 4],
                    correlation_q15: [0, 1, 23170, i32::from(i16::MAX)][(trial / 16) % 4],
                };
                for for_ljc in [false, true] {
                    let search = Search {
                        rate,
                        complexity,
                        threshold_q16: [0, 45875, 52429, 65535][(trial / 4) % 4],
                        threshold_q15: [0, 11469, 14746, i16::MAX][(trial / 16) % 4],
                        for_ljc,
                    };
                    let actual = check_search(&input, history, search);
                    voiced[kind] |= actual.signal == SignalType::Voiced;
                    if kind == 3 {
                        assert_eq!(actual.signal, SignalType::Unvoiced);
                    }
                }
            }
            assert!(voiced[1] && voiced[2], "{rate:?}, {complexity:?}");

            for trial in 0..12 {
                let input: Vec<_> = (0..2 * frame)
                    .map(|i| match trial {
                        0 => i16::MIN,
                        1 => i16::MAX,
                        2 if i.is_multiple_of(2) => i16::MIN,
                        2 => i16::MAX,
                        3 if i == frame => i16::MIN,
                        3 => 0,
                        _ => random.next().unwrap() >> (trial - 4),
                    })
                    .collect();
                check_search(
                    &input,
                    History::default(),
                    Search {
                        rate,
                        complexity,
                        threshold_q16: 45875,
                        threshold_q15: 11469,
                        for_ljc: false,
                    },
                );
            }
        }
    }
}

#[test]
fn encoder_pitch_lags_match_with_continuous_history_and_lookahead() {
    let mut random = noise(0x153e_7cbd);
    for rate in RATES {
        let frame = frame_length(rate);
        let lookahead = encode::LOOKAHEAD_MS * (rate.hz() as usize / 1000);
        for complexity in COMPLEXITIES {
            let mut history = History {
                previous_lag: 100,
                correlation_q15: 0,
            };
            let mut previous_signal = SignalType::Unvoiced;
            for kind in 0..4 {
                let input = pcm(9 * frame + lookahead, kind, 3, rate, &mut random);
                let mut voiced = false;
                for number in 0..8 {
                    let buffer = &input[number * frame..(number + 2) * frame + lookahead];
                    let settings = Settings {
                        rate,
                        complexity,
                        previous_signal,
                        speech_activity_q8: [0, 1, 128, 255, 256][number % 5],
                        input_tilt_q15: [i16::MIN, -16121, 0, 14756, i16::MAX][number % 5],
                    };
                    let mut actual_residual = vec![i16::MAX; buffer.len()];
                    let mut expected_residual = vec![i16::MIN; buffer.len()];
                    let expected = sdk::find_pitch_lags(
                        buffer,
                        &mut expected_residual,
                        sdk::Settings {
                            rate_khz: (rate.hz() / 1000) as i32,
                            complexity: complexity as i32,
                            speech_activity_q8: settings.speech_activity_q8,
                            previous_signal: previous_signal as i32,
                            input_tilt_q15: i32::from(settings.input_tilt_q15),
                        },
                        history.previous_lag,
                        history.correlation_q15,
                    );
                    let (actual, gain) =
                        find_pitch_lags(buffer, &mut actual_residual, settings, &mut history);
                    let context =
                        format_args!("{rate:?}, {complexity:?}, signal {kind}, frame {number}");
                    assert_estimate(&actual, &expected, context);
                    assert_eq!(actual_residual, expected_residual, "{context}");
                    assert_eq!(gain, expected.prediction_gain_q16, "{context}");
                    assert_eq!(history.previous_lag, expected.previous_lag, "{context}");
                    assert_eq!(
                        history.correlation_q15, expected.correlation_q15,
                        "{context}"
                    );

                    voiced |= actual.signal == SignalType::Voiced;
                    previous_signal = actual.signal;
                    // The frame encoder updates this after it consumes the pitch result.
                    history.previous_lag = actual.pitch_out[3];
                }
                if kind != 2 {
                    assert_eq!(voiced, kind == 1, "{rate:?}, {complexity:?}, signal {kind}");
                }
            }
        }
    }
}

fn check_search(input: &[i16], history: History, search: Search) -> Estimate {
    let actual = estimate(input, history, search);
    let expected = sdk::analyze(
        input,
        sdk::Search {
            rate_khz: (search.rate.hz() / 1000) as i32,
            complexity: search.complexity as i32,
            threshold_q16: search.threshold_q16,
            threshold_q15: search.threshold_q15,
            for_ljc: search.for_ljc,
        },
        history.previous_lag,
        history.correlation_q15,
    );
    assert_estimate(
        &actual,
        &expected,
        format_args!(
            "{:?}, {:?}, previous {history:?}, thresholds ({}, {}), LJC {}",
            search.rate,
            search.complexity,
            search.threshold_q16,
            search.threshold_q15,
            search.for_ljc,
        ),
    );
    assert_eq!(history.previous_lag, expected.previous_lag);
    actual
}

fn assert_estimate(actual: &Estimate, expected: &sdk::Result, context: core::fmt::Arguments<'_>) {
    assert_eq!(actual.signal as i32, expected.signal, "{context}");
    assert_eq!(actual.pitch_out, expected.pitch_out, "{context}");
    assert_eq!(actual.lag_index as i32, expected.lag_index, "{context}");
    assert_eq!(
        actual.contour_index as i32, expected.contour_index,
        "{context}"
    );
    assert_eq!(
        actual.correlation_q15, expected.correlation_q15,
        "{context}"
    );
}
