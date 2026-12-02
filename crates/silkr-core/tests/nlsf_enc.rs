use silkr_core::{Complexity, InternalSampleRate, fixed};
use silkr_sys::oracle::nlsf_enc as sdk;

#[expect(
    dead_code,
    reason = "the tests compile only the encoder analysis callers"
)]
#[path = "../src/codec/mod.rs"]
mod codec;
#[expect(dead_code, reason = "the tests use a subset of the shared DSP helpers")]
#[path = "../src/dsp/mod.rs"]
mod dsp;
#[expect(
    dead_code,
    reason = "the decoder and other analysis stages are tested separately"
)]
#[path = "../src/lpc/mod.rs"]
mod lpc;
#[path = "../src/tables/lsf_cos.rs"]
mod lsf_cos;
#[path = "nlsf_enc/pcm.rs"]
mod pcm;

mod tables {
    pub(crate) use crate::lsf_cos;
    pub(crate) use silkr_core::tables::{gain, ltp, nlsf};
}

use codec::{
    define::{LTP_ORDER, MAX_LPC_ORDER, MIN_LPC_ORDER},
    state::SignalType,
};
use lpc::{nlsf_quantize as quantizer, vq::nearest_weighted};
use tables::{
    ltp::{GAIN_RATES_Q6, GAIN_VECTORS_Q14},
    nlsf::{CB0_10, CB0_16, CB1_10, CB1_16, Codebook},
};

const COMPLEXITIES: [Complexity; 3] = [Complexity::Low, Complexity::Medium, Complexity::High];
const WIDE_RATES: [InternalSampleRate; 3] = [
    InternalSampleRate::Hz12000,
    InternalSampleRate::Hz16000,
    InternalSampleRate::Hz24000,
];

fn words(seed: i32) -> impl Iterator<Item = i32> {
    core::iter::successors(Some(seed), |&value| Some(fixed::rand32(value))).skip(1)
}

#[test]
fn laroia_weights_match_at_gap_and_frequency_boundaries() {
    check_weights::<MIN_LPC_ORDER>();
    check_weights::<MAX_LPC_ORDER>();
}

fn check_weights<const ORDER: usize>() {
    let mut random = words(0x2a0b_a501);
    for trial in 0..256 {
        let mut frequencies = match trial {
            0 => [0; ORDER],
            1 => [32767; ORDER],
            2..=5 => core::array::from_fn(|i| i as i32 * (trial - 1)),
            _ => core::array::from_fn(|_| random.next().unwrap() & 32767),
        };
        frequencies.sort_unstable();
        assert_eq!(
            quantizer::laroia_weights(&frequencies),
            sdk::laroia_weights(&frequencies)
        );
    }
}

#[test]
fn direct_msvq_matches_with_ties_and_fluctuation_penalties() {
    check_msvq([&CB0_10, &CB1_10]);
    check_msvq([&CB0_16, &CB1_16]);
}

fn check_msvq<const ORDER: usize>(books: [&Codebook<ORDER>; 2]) {
    let mut random = words(0x32cf_5408);
    let previous = evenly_spaced();
    for (signal, book) in books.into_iter().enumerate() {
        for complexity in COMPLEXITIES {
            let mut penalty_changed_path = false;
            for trial in 0..64 {
                let frequencies = test_frequencies(trial, &mut random);
                let (weights, mu) = match trial {
                    0 => ([0; ORDER], 0),
                    1 => ([i32::from(i16::MAX); ORDER], 164),
                    _ => (quantizer::laroia_weights(&frequencies), 66),
                };
                let encode = |fluctuation: Option<i32>| {
                    let actual = quantizer::encode(
                        &frequencies,
                        book,
                        &weights,
                        mu,
                        fluctuation.map(|weight| (&previous, weight)),
                        complexity,
                    );
                    let expected = sdk::encode(
                        &frequencies,
                        &previous,
                        &weights,
                        signal as i32,
                        complexity as i32,
                        mu,
                        fluctuation,
                    );
                    assert_quantized(&actual, &expected);
                    actual.indices
                };
                let unpenalized = encode(None);
                let penalized = encode(Some(13107));
                penalty_changed_path |= unpenalized != penalized;
                if trial == 0 {
                    assert!(unpenalized.iter().all(|&index| index == 0));
                }
            }
            assert!(
                penalty_changed_path,
                "order {ORDER}, signal {signal}, {complexity:?}"
            );
        }
    }
}

#[test]
fn process_nlsfs_matches_all_bandwidths_and_interpolation_weights() {
    check_process(InternalSampleRate::Hz8000, [&CB0_10, &CB1_10]);
    for rate in WIDE_RATES {
        check_process(rate, [&CB0_16, &CB1_16]);
    }
}

fn check_process<const ORDER: usize>(rate: InternalSampleRate, books: [&Codebook<ORDER>; 2]) {
    let mut random = words(rate.hz() as i32);
    for (signal, book) in [SignalType::Voiced, SignalType::Unvoiced]
        .into_iter()
        .zip(books)
    {
        for complexity in COMPLEXITIES {
            for trial in 0..12 {
                let frequencies = test_frequencies(trial, &mut random);
                let previous = test_frequencies(trial + 1, &mut random);
                for blend in 0..=4 {
                    for use_interpolation in [false, true] {
                        let settings = quantizer::Settings {
                            signal,
                            complexity,
                            speech_activity_q8: [0, 1, 128, 255, 256][trial % 5],
                            sparseness_q8: [256, 255, 128, 1, 0][(trial / 2) % 5],
                            use_interpolation,
                            interpolation_q2: blend,
                            first_frame_after_reset: trial.is_multiple_of(2),
                        };
                        let (actual, coefficients) =
                            quantizer::process(&frequencies, &previous, book, settings);
                        let (expected, sdk_coefficients) = sdk::process(
                            &frequencies,
                            &previous,
                            (rate.hz() / 1000) as i32,
                            sdk_settings(settings),
                        );
                        assert_quantized(&actual, &expected);
                        assert_eq!(
                            coefficients, sdk_coefficients,
                            "{rate:?}, {signal:?}, {complexity:?}, trial {trial}, blend {blend}, enabled {use_interpolation}"
                        );
                        if !use_interpolation || blend == 4 {
                            assert_eq!(coefficients[0], coefficients[1]);
                        }
                    }
                }
            }
        }
    }
}

fn sdk_settings(settings: quantizer::Settings) -> sdk::Settings {
    sdk::Settings {
        signal: settings.signal as i32,
        complexity: settings.complexity as i32,
        speech_activity_q8: settings.speech_activity_q8,
        sparseness_q8: settings.sparseness_q8,
        use_interpolation: i32::from(settings.use_interpolation),
        interpolation_q2: settings.interpolation_q2 as i32,
        first_frame_after_reset: i32::from(settings.first_frame_after_reset),
    }
}

fn evenly_spaced<const ORDER: usize>() -> [i32; ORDER] {
    core::array::from_fn(|i| ((i + 1) * 32768 / (ORDER + 1)) as i32)
}

fn test_frequencies<const ORDER: usize>(
    trial: usize,
    random: &mut impl Iterator<Item = i32>,
) -> [i32; ORDER] {
    let mut frequencies = evenly_spaced();
    match trial {
        0 => {}
        1 => {
            frequencies[0] = 0;
            frequencies[ORDER - 1] = 32767;
        }
        2 => frequencies[1] = frequencies[0] + 3,
        _ => {
            for frequency in &mut frequencies {
                *frequency = random.next().unwrap() & 32767;
            }
            frequencies.sort_unstable();
        }
    }
    frequencies
}

fn assert_quantized<const ORDER: usize>(
    actual: &quantizer::QuantizedNlsf<ORDER>,
    expected: &sdk::QuantizedNlsf<ORDER>,
) {
    assert_eq!(actual.indices, expected.indices.map(|index| index as usize));
    assert_eq!(actual.frequencies_q15, expected.frequencies_q15);
}

#[test]
fn weighted_ltp_search_matches_real_codebooks_and_wrapping_boundaries() {
    let mut random = words(0x278e_62ab);
    for trial in 0..256 {
        let input: [i16; LTP_ORDER] =
            core::array::from_fn(|_| (random.next().unwrap() >> 16) as i16);
        let direction: [i32; LTP_ORDER] = core::array::from_fn(|_| random.next().unwrap() >> 25);
        let matrix = core::array::from_fn(|row| {
            core::array::from_fn(|col| {
                direction[row] * direction[col] + if row == col { 1 << 15 } else { 0 }
            })
        });
        for (vectors, rates) in GAIN_VECTORS_Q14.into_iter().zip(GAIN_RATES_Q6) {
            let weight = [0, 1, 256, i32::from(i16::MAX)][trial % 4];
            assert_eq!(
                nearest_weighted(&input, &matrix, vectors, rates, weight),
                sdk::nearest_weighted(&input, &matrix, vectors, rates, weight)
            );
        }
    }
    let input = [i16::MAX, i16::MIN, i16::MAX, i16::MIN, i16::MAX];
    let vectors = [[i16::MIN, i16::MAX, i16::MIN, i16::MAX, i16::MIN]; 2];
    let weights =
        core::array::from_fn(|i| core::array::from_fn(|j| if i == j { 1 << 28 } else { 0 }));
    let expected = sdk::nearest_weighted(&input, &weights, &vectors, &[1, 1], 1);
    assert_eq!(expected.0, 0);
    assert_eq!(
        nearest_weighted(&input, &weights, &vectors, &[1, 1], 1),
        expected
    );
}
