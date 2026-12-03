use silkr_core::{Complexity, InternalSampleRate, fixed};
use silkr_sys::oracle::shaping as sdk;

#[expect(dead_code, reason = "shaping consumes a subset of shared codec state")]
#[path = "../src/codec/mod.rs"]
mod codec;
#[expect(dead_code, reason = "shaping consumes a subset of shared DSP stages")]
#[path = "../src/dsp/mod.rs"]
mod dsp;
#[path = "../src/lpc"]
mod lpc {
    #[expect(dead_code, reason = "shaping expands wide coefficients only")]
    pub(crate) mod bandwidth;
    #[expect(dead_code, reason = "shaping uses Q24 prediction coefficients")]
    pub(crate) mod pred_gain;
    #[expect(dead_code, reason = "shaping uses Q16 reflection coefficients")]
    pub(crate) mod reflection;
}
#[path = "../src/encoder/shaping/mod.rs"]
mod shaping;

use codec::{define::frame_length, state::SignalType};
use shaping::{AnalysisInput, AnalysisState, Parameters, Pitch, Settings, prefilter::Prefilter};

const RATES: [(InternalSampleRate, [i32; 3]); 4] = [
    (InternalSampleRate::Hz8000, [6000, 11000, 20000]),
    (InternalSampleRate::Hz12000, [10000, 16000, 27000]),
    (InternalSampleRate::Hz16000, [14000, 24000, 38000]),
    (InternalSampleRate::Hz24000, [25000, 38000, 64000]),
];
const COMPLEXITIES: [Complexity; 3] = [Complexity::Low, Complexity::Medium, Complexity::High];
const FRAMES: usize = 20;

#[test]
fn shaping_and_prefilter_match_across_bandwidths_complexities_and_bitrates() {
    for (rate, bitrates) in RATES {
        let frame = frame_length(rate);
        let rate_khz = rate.hz() as usize / 1000;
        let pcm = stream_pcm(frame, rate_khz);

        for (index, complexity) in COMPLEXITIES.into_iter().enumerate() {
            let settings = Settings::new(rate, complexity);
            let reference_settings = sdk::Settings {
                rate_khz: rate_khz as i32,
                complexity: index as i32,
            };
            let lookahead = settings.lookahead();
            let mut previous_snr_q7 = 0;
            for bitrate in bitrates {
                let mut filter = Prefilter::default();
                let mut analysis = AnalysisState::default();
                let mut reference_filter = sdk::Prefilter::default();
                let mut history = sdk::History::default();
                let mut types = [false; 2];
                let mut offsets = [false; 2];
                let mut carried_voiced_lag = false;
                let mut de_essing = false;
                let mut residual = Pcm([0; 481]);

                for case in 0..FRAMES {
                    let start = case * frame;
                    let residual_offset = case % 2;
                    let residual = &mut residual.0[residual_offset..residual_offset + frame];
                    let (mut reference_input, layout) = sdk::prepare(
                        &pcm[start..start + 2 * frame + 5 * rate_khz],
                        residual,
                        reference_settings,
                        bitrate,
                    );
                    if case == 0 {
                        assert!(reference_input.snr_db_q7 > previous_snr_q7);
                        previous_snr_q7 = reference_input.snr_db_q7;
                        assert_eq!(lookahead, layout.lookahead as usize);
                        assert_eq!(layout.window as usize, frame / 4 + 2 * lookahead);
                        assert_eq!(layout.order, [8, 12, 16][index]);
                        assert_eq!(layout.warping_q16 > 0, complexity != Complexity::Low);
                    }
                    reference_input.buffered_ms = [0, 1, 45, 100][case % 4];
                    reference_input.fec_snr_comp_q8 = [0, 896, 1536][case % 3];
                    // Exercise the exact FEC activity threshold and both Q8 endpoints.
                    if case >= FRAMES - 4 {
                        reference_input.speech_activity_q8 =
                            [0, 128, 129, 256][case - (FRAMES - 4)];
                    }

                    let input = analysis_input(reference_input);
                    let signal = input.pitch.signal;
                    let label = (rate, complexity, bitrate, case, signal);
                    types[signal as usize] = true;
                    carried_voiced_lag |=
                        signal == SignalType::Unvoiced && case > 0 && filter.previous_lag > 0;
                    de_essing |= signal == SignalType::Unvoiced
                        && input.tilt_q15 < 0
                        && input.speech_activity_q8 > 0
                        && reference_input.fec_snr_comp_q8 > 0;

                    let current = start + frame;
                    let window = &pcm[current - lookahead..current + frame + lookahead];
                    let mut expected_pcm = vec![0; frame];
                    let expected = sdk::run(
                        window,
                        residual,
                        &mut expected_pcm,
                        reference_settings,
                        &reference_input,
                        &mut history,
                        &mut reference_filter,
                    );
                    let actual = analysis.analyze(window, residual, settings, &input);
                    assert_eq!(actual, parameters(expected), "{label:?}");
                    if signal == SignalType::Unvoiced {
                        offsets[usize::from(actual.quant_offset)] = true;
                    }
                    assert_eq!(analysis, analysis_history(&history), "{label:?}");

                    let mut weighted = vec![0; frame];
                    filter.filter(
                        &pcm[current..current + frame],
                        &mut weighted,
                        settings,
                        input.pitch,
                        &actual,
                    );
                    assert_eq!(weighted, expected_pcm, "{label:?}");
                    assert_eq!(filter, filter_history(&reference_filter), "{label:?}");
                }
                let label = (rate, complexity, bitrate);
                assert_eq!(types, [true; 2], "{label:?}");
                assert_eq!(offsets, [true; 2], "{label:?}");
                assert!(carried_voiced_lag, "{label:?}");
                if rate_khz >= 16 {
                    assert!(de_essing, "{label:?}");
                }
            }
        }
    }
}

#[repr(align(4))]
struct Pcm<const N: usize>([i16; N]);

fn stream_pcm(frame: usize, rate_khz: usize) -> Vec<i16> {
    let mut random = 0x5bc9_41ab;
    (0..(FRAMES + 1) * frame + 5 * rate_khz)
        .map(|i| {
            random = fixed::rand32(random);
            let noise = (random >> 16) as i16;
            let phase = core::f64::consts::TAU * 143.0 * i as f64 / (rate_khz * 1000) as f64;
            let tone = phase.sin() + 0.23 * (2.0 * phase).sin() + 0.16 * (3.0 * phase).sin();
            match i / frame {
                0..=2 | 10..=11 => (16000.0 * tone) as i16,
                3 | 7 => noise,
                4 => 0,
                5 => {
                    if i % 2 == 0 {
                        i16::MIN
                    } else {
                        i16::MAX
                    }
                }
                6 => {
                    if i % frame < frame / 2 {
                        i16::MIN
                    } else {
                        i16::MAX
                    }
                }
                8 | 13 => {
                    if (i / (2 * rate_khz)).is_multiple_of(2) {
                        noise
                    } else {
                        0
                    }
                }
                9 => i16::from(i % 2 == 0),
                12 => (42000.0 * tone) as i16,
                14..=15 => noise >> 4,
                16 => i16::MAX,
                17..=18 => {
                    let phase = core::f64::consts::TAU * i as f64;
                    let narrow_band = (phase * 0.31).sin()
                        + (phase * 0.36).sin()
                        + (phase * 0.41).sin()
                        + (phase * 0.46).sin();
                    (7000.0 * narrow_band) as i16
                }
                _ => (noise >> 5).saturating_add((9000.0 * tone) as i16),
            }
        })
        .collect()
}

fn analysis_input(input: sdk::Input) -> AnalysisInput {
    AnalysisInput {
        snr_db_q7: input.snr_db_q7,
        buffered_ms: input.buffered_ms,
        fec_snr_comp_q8: input.fec_snr_comp_q8,
        speech_activity_q8: input.speech_activity_q8,
        ltp_correlation_q15: input.ltp_correlation_q15,
        prediction_gain_q16: input.prediction_gain_q16,
        quality_q15: [input.quality_q15[0], input.quality_q15[1]],
        tilt_q15: input.tilt_q15,
        pitch: Pitch {
            signal: if input.signal == 0 {
                SignalType::Voiced
            } else {
                SignalType::Unvoiced
            },
            lags: input.lags,
        },
    }
}

fn parameters(reference: sdk::Parameters) -> Parameters {
    Parameters {
        gains_q16: reference.gains_q16,
        pre_gains_q14: reference.pre_gains_q14,
        analysis_ar_q13: reference.analysis_ar_q13,
        synthesis_ar_q13: reference.synthesis_ar_q13,
        lf_shaping_q14: reference.lf_shaping_q14,
        harmonic_boost_q14: reference.harmonic_boost_q14,
        harmonic_shape_gain_q14: reference.harmonic_shape_gain_q14,
        tilt_q14: reference.tilt_q14,
        current_snr_db_q7: reference.current_snr_db_q7,
        input_quality_q14: reference.input_quality_q14,
        coding_quality_q14: reference.coding_quality_q14,
        sparseness_q8: reference.sparseness_q8,
        quant_offset: reference.quant_offset != 0,
    }
}

fn analysis_history(reference: &sdk::History) -> AnalysisState {
    AnalysisState {
        average_gain_q16: reference.average_gain_q16,
        harmonic_boost_q16: reference.harmonic_boost_q16,
        harmonic_shape_gain_q16: reference.harmonic_shape_gain_q16,
        tilt_q16: reference.tilt_q16,
    }
}

fn filter_history(reference: &sdk::Prefilter) -> Prefilter {
    Prefilter {
        ltp: reference.ltp,
        ar_q14: reference.ar_q14,
        ltp_index: reference.ltp_index,
        lf_ar_q12: reference.lf_ar_q12,
        lf_ma_q12: reference.lf_ma_q12,
        harmonic_hp: i16::try_from(reference.harmonic_hp).unwrap(),
        previous_lag: reference.previous_lag,
    }
}
