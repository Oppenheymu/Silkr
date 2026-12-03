use alloc::{vec, vec::Vec};
use core::fmt::Debug;

use super::{dsp::filter, random_words, sdk};

#[test]
fn biquads_match_sdk_samples_and_state() {
    let mut random = random_words(0x03cc_12ac);
    for (case, pcm) in pcm_cases().enumerate() {
        let (b, a, initial) = if case == 0 {
            (
                [i32::MIN, i32::MAX, 1],
                [i32::MIN, i32::MAX],
                [i32::MAX, i32::MIN],
            )
        } else {
            (draw(&mut random), draw(&mut random), draw(&mut random))
        };
        compare_filter(
            &pcm,
            initial,
            |input, state, output| filter::biquad_alt(input, &b, &a, state, output),
            |input, state, output| sdk::biquad_alt(input, &b, &a, state, output),
        );

        let b = b.map(|value| (value >> 16) as i16);
        let a = a.map(|value| (value >> 16) as i16);
        compare_filter(
            &pcm,
            initial,
            |input, state, output| filter::biquad(input, &b, &a, state, output),
            |input, state, output| sdk::biquad(input, &b, &a, state, output),
        );
    }
}

#[test]
fn prediction_filters_match_sdk_samples_and_state() {
    let mut random = random_words(0x100f_aa0b);
    for pcm in pcm_cases() {
        let coefficients: Vec<i16> = [i16::MIN, i16::MAX]
            .into_iter()
            .chain(random.by_ref().map(|word| word as i16))
            .take(16)
            .collect();
        for order in [1, 2, 5, 10, 16] {
            let coefficients = &coefficients[..order];
            let initial: Vec<_> = [i32::MIN, i32::MAX]
                .into_iter()
                .chain(random.by_ref())
                .take(order)
                .collect();
            compare_filter(
                &pcm,
                initial.clone(),
                |input, state, output| filter::ma_prediction(input, coefficients, state, output),
                |input, state, output| sdk::ma_prediction(input, coefficients, state, output),
            );
            if order.is_multiple_of(2) {
                compare_filter(
                    &pcm,
                    initial
                        .iter()
                        .map(|&word| (word >> 16) as i16)
                        .collect::<Vec<_>>(),
                    |input, state, output| {
                        filter::lpc_analysis_filter(input, coefficients, state, output)
                    },
                    |input, state, output| {
                        sdk::lpc_analysis_filter(input, coefficients, state, output)
                    },
                );
            }
        }
    }
}

#[test]
fn analysis_filter_bank_matches_sdk_bands_and_state() {
    let mut random = random_words(0x7abd_a23c);
    for (case, pcm) in pcm_cases().enumerate() {
        let mut state = if case == 0 {
            [i32::MIN, i32::MAX]
        } else {
            draw(&mut random)
        };
        let mut whole_state = state;
        let mut sdk_state = state;
        let (mut low, mut high) = (vec![0; pcm.len() / 2], vec![0; pcm.len() / 2]);
        sdk::ana_filt_bank_1(&pcm, &mut whole_state, &mut low, &mut high);
        let mut start = 0;
        // Intermediate chunks end on pair boundaries. The final odd sample is ignored.
        for end in [0, pcm.len().min(2), pcm.len().min(8), pcm.len()] {
            let input = &pcm[start..end];
            let band_len = input.len() / 2;
            let (mut actual_low, mut actual_high) = (vec![0; band_len], vec![0; band_len]);
            let (mut sdk_low, mut sdk_high) = (vec![0; band_len], vec![0; band_len]);
            filter::ana_filt_bank_1(input, &mut state, &mut actual_low, &mut actual_high);
            sdk::ana_filt_bank_1(input, &mut sdk_state, &mut sdk_low, &mut sdk_high);
            assert_eq!(actual_low, sdk_low, "low band for {start}..{end}");
            assert_eq!(actual_high, sdk_high, "high band for {start}..{end}");
            assert_eq!(actual_low, low[start / 2..end / 2]);
            assert_eq!(actual_high, high[start / 2..end / 2]);
            assert_eq!(state, sdk_state, "state after {end} samples");
            start = end;
        }
        assert_eq!(state, whole_state);
    }
}

fn compare_filter<S: Clone + Debug + PartialEq>(
    pcm: &[i16],
    initial_state: S,
    rust: impl Fn(&[i16], &mut S, &mut [i16]),
    sdk: impl Fn(&[i16], &mut S, &mut [i16]),
) {
    let (mut state, mut sdk_state, mut whole_state) =
        (initial_state.clone(), initial_state.clone(), initial_state);
    let (mut actual, mut expected, mut whole) =
        (vec![0; pcm.len()], vec![0; pcm.len()], vec![0; pcm.len()]);
    sdk(pcm, &mut whole_state, &mut whole);
    let mut start = 0;
    for end in [0, pcm.len().min(1), pcm.len().min(6), pcm.len()] {
        rust(&pcm[start..end], &mut state, &mut actual[start..end]);
        sdk(&pcm[start..end], &mut sdk_state, &mut expected[start..end]);
        assert_eq!(
            actual[start..end],
            expected[start..end],
            "samples {start}..{end}"
        );
        assert_eq!(state, sdk_state, "state after {end} samples");
        start = end;
    }
    assert_eq!(actual, whole);
    assert_eq!(state, whole_state);
}

fn draw<const N: usize>(random: &mut impl Iterator<Item = i32>) -> [i32; N] {
    core::array::from_fn(|_| random.next().unwrap())
}

fn pcm_cases() -> impl Iterator<Item = Vec<i16>> {
    let mut random = random_words(0x7fa4_224c);
    let extremes = [i16::MIN, i16::MAX, i16::MIN, 0, -1, 1, i16::MAX];
    [extremes.to_vec(), vec![], vec![i16::MIN], vec![0; 320]]
        .into_iter()
        .chain((2..=65).map(move |len| random.by_ref().take(len).map(|word| word as i16).collect()))
}
