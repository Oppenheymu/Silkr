use super::{MAX_LPC_ORDER, MIN_LPC_ORDER, fixed, nlsf, random_words, sdk};
use crate::lpc::{bandwidth, nlsf::to_lpc as prediction, pred_gain};
use crate::tables::nlsf::{CB0_10, CB0_16, Codebook};

#[test]
fn standalone_nlsf_stabilization_matches_sdk_on_disordered_frequencies() {
    compare_stabilization(&CB0_10);
    compare_stabilization(&CB0_16);
}

fn compare_stabilization<const ORDER: usize>(book: &Codebook<ORDER>) {
    let mut words = random_words(0x29ca_5e78);
    for trial in 0..1024 {
        let mut values: [i32; ORDER] = core::array::from_fn(|index| match trial {
            0 => 0,
            1 => 32767,
            2 => (ORDER - index) as i32 * 32767 / ORDER as i32,
            3 => [-32768, 65535][index % 2],
            _ => i32::from(words.next().unwrap() as i16) + 16384,
        });
        let mut expected = values;
        sdk::stabilize(&mut expected, book.min_delta_q15());
        nlsf::stabilize(&mut values, book.min_delta_q15());
        assert_eq!(values, expected, "order {ORDER}, trial {trial}");
    }
}

#[test]
fn nlsf_conversion_matches_sdk_with_coefficient_limiting_and_stability_retries() {
    compare_conversion::<MIN_LPC_ORDER>();
    compare_conversion::<MAX_LPC_ORDER>();
}

fn compare_conversion<const ORDER: usize>() {
    let mut words = random_words(0x312f_b5c4);
    let mut saw_stability_retry = false;
    let mut saw_zero_fallback = false;
    for trial in 0..2048 {
        let mut frequencies: [i32; ORDER] = core::array::from_fn(|index| match trial {
            0 => 0,
            1 => 32767,
            2 => [0, 32767][index % 2],
            3 => 16384,
            4 => (index as i32 + 1) * 32768 / (ORDER as i32 + 1),
            _ => words.next().unwrap() & 32767,
        });
        if trial % 2 == 0 && trial > 4 {
            frequencies.sort_unstable();
        }
        let raw = prediction::nlsf_to_lpc(&frequencies);
        assert_eq!(
            raw,
            sdk::nlsf_to_lpc(&frequencies, false),
            "order {ORDER}, trial {trial}"
        );
        if trial == 0 {
            // The unexpanded first coefficient is ORDER * 4096 for all-zero NLSFs.
            assert!(ORDER as i32 * 4096 > i32::from(i16::MAX));
            assert!(raw[0] < i16::MAX);
        }
        let stable = prediction::nlsf_to_stable_lpc(&frequencies);
        assert_eq!(
            stable,
            sdk::nlsf_to_lpc(&frequencies, true),
            "order {ORDER}, trial {trial}"
        );
        assert!(pred_gain::inverse_pred_gain_q12(&stable).is_ok());
        if pred_gain::inverse_pred_gain_q12(&raw).is_err() && stable != [0; ORDER] {
            assert_ne!(raw, stable);
            saw_stability_retry = true;
        }
        saw_zero_fallback |= raw != [0; ORDER] && stable == [0; ORDER];
    }
    assert!(saw_stability_retry, "order {ORDER}");
    assert!(saw_zero_fallback, "order {ORDER}");
}

#[test]
fn inverse_gain_matches_sdk_at_reflection_limits_and_through_recursion() {
    compare_inverse_gain::<MIN_LPC_ORDER>();
    compare_inverse_gain::<MAX_LPC_ORDER>();
}

fn compare_inverse_gain<const ORDER: usize>() {
    let mut words = random_words(0x561e_fae4);
    for last in [i16::MIN, -4096, -4095, 0, 4094, 4095, 4096, i16::MAX] {
        let mut input = [0; ORDER];
        input[ORDER - 1] = last;
        assert_eq!(
            pred_gain::inverse_pred_gain_q12(&input),
            sdk::inverse_pred_gain_q12(&input)
        );
        assert_eq!(
            pred_gain::inverse_pred_gain_q12(&input).is_ok(),
            (-4095..=4095).contains(&last)
        );
    }
    for last in [
        i32::MIN,
        -65521 << 8,
        -65520 << 8,
        0,
        (65520 << 8) + 127,
        (65520 << 8) + 128,
        i32::MAX,
    ] {
        let mut input = [0; ORDER];
        input[ORDER - 1] = last;
        assert_eq!(
            pred_gain::inverse_pred_gain_q24(&input),
            sdk::inverse_pred_gain_q24(&input)
        );
    }
    let mut saw_partial_gain = false;
    for trial in 0..2048 {
        let q12: [i16; ORDER] =
            core::array::from_fn(|_| (words.next().unwrap() as i16) >> (trial % 10));
        let q24 = q12.map(|coefficient| {
            (i32::from(coefficient) << 12) + (words.next().unwrap() & 4095) - 2048
        });
        let expected = sdk::inverse_pred_gain_q12(&q12);
        assert_eq!(pred_gain::inverse_pred_gain_q12(&q12), expected);
        assert_eq!(
            pred_gain::inverse_pred_gain_q24(&q24),
            sdk::inverse_pred_gain_q24(&q24)
        );
        saw_partial_gain |= expected.is_err_and(|gain| gain < 1 << 30);
    }
    assert!(saw_partial_gain, "order {ORDER}");
}

#[test]
fn bandwidth_expanders_match_sdk_on_both_word_widths() {
    let mut words = random_words(0x31af_b526);
    for order in [1, MIN_LPC_ORDER, MAX_LPC_ORDER] {
        for trial in 0..1024 {
            let chirp = match trial {
                0 => 0,
                1 => 1,
                2 => 32768,
                3 => 65470,
                4 => 65535,
                5 => 65536,
                6 => i32::MIN,
                7 => i32::MAX,
                _ => words.next().unwrap() & 65535,
            };
            let mut wide = core::array::from_fn::<_, MAX_LPC_ORDER, _>(|index| match trial {
                0..=7 => [i32::MIN, i32::MAX, 0, -1][index % 4],
                _ => words.next().unwrap(),
            });
            let mut narrow = wide.map(|word| (word >> 16) as i16);
            let mut expected_wide = wide;
            let mut expected_narrow = narrow;
            sdk::expand_i32(&mut expected_wide[..order], chirp);
            sdk::expand_q12(&mut expected_narrow[..order], chirp);
            bandwidth::expand_i32(&mut wide[..order], chirp);
            bandwidth::expand_q12(&mut narrow[..order], chirp);
            assert_eq!(wide, expected_wide, "order {order}, chirp {chirp}");
            assert_eq!(narrow, expected_narrow, "order {order}, chirp {chirp}");
        }
    }
}

#[test]
fn interpolation_matches_sdk_at_each_q2_weight() {
    let mut words = random_words(0x02a9_7ee3);
    for trial in 0..512 {
        let first: [i32; MAX_LPC_ORDER] = core::array::from_fn(|index| match trial {
            0 => [i32::MIN, i32::MAX, -1, 0][index % 4],
            _ => words.next().unwrap(),
        });
        let second = first.map(|word| {
            if trial == 0 {
                fixed::sub32(-1, word)
            } else {
                words.next().unwrap()
            }
        });
        let short_first: &[i32; MIN_LPC_ORDER] = first[..MIN_LPC_ORDER].try_into().unwrap();
        let short_second: &[i32; MIN_LPC_ORDER] = second[..MIN_LPC_ORDER].try_into().unwrap();
        for weight in 0..=4 {
            assert_eq!(
                nlsf::interpolate(&first, &second, weight),
                sdk::interpolate(&first, &second, weight)
            );
            assert_eq!(
                nlsf::interpolate(short_first, short_second, weight),
                sdk::interpolate(short_first, short_second, weight)
            );
        }
    }
}
