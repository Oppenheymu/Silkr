use super::{MAX_LPC_ORDER, MIN_LPC_ORDER, random_words, sdk};
use crate::lpc::{nlsf::prediction::nlsf_to_stable_lpc, synthesis};

#[test]
fn synthesis_matches_sdk_for_pcm_and_boundary_states() {
    compare_filter::<MIN_LPC_ORDER>();
    compare_filter::<MAX_LPC_ORDER>();
}

fn compare_filter<const ORDER: usize>() {
    let mut words = random_words(0x52af_8713);
    let frequencies = core::array::from_fn(|index| (index as i32 + 1) * 32768 / (ORDER as i32 + 1));
    for trial in 0..128 {
        let coefficients: [i16; ORDER] = match trial {
            0..=2 => nlsf_to_stable_lpc(&frequencies),
            3 => core::array::from_fn(|i| [i16::MIN, i16::MAX][i % 2]),
            _ => core::array::from_fn(|_| (words.next().unwrap() >> 16) as i16),
        };
        let input: [i16; 480] = core::array::from_fn(|index| match trial {
            0 => 0,
            1 => (24_000.0 * (index as f64 * core::f64::consts::TAU / 64.0).sin()) as i16,
            3 => [i16::MIN, i16::MAX][index % 2],
            _ => (words.next().unwrap() >> 16) as i16,
        });
        let gain = match trial {
            0..=2 => 1 << 26,
            3 => i32::MAX,
            4 => i32::MIN,
            _ => words.next().unwrap(),
        };
        let mut state: [i32; ORDER] = core::array::from_fn(|index| match trial {
            0..=2 => 0,
            3 => [i32::MIN, i32::MAX, 0, -1][index % 4],
            _ => words.next().unwrap(),
        });
        let mut expected_state = state;
        let mut output = [0; 480];
        let mut expected = [0; 480];
        for (start, end) in [(0, 0), (0, 1), (1, 33), (33, 480)] {
            synthesis::synthesis_filter(
                &input[start..end],
                &coefficients,
                gain,
                &mut state,
                &mut output[start..end],
            );
            sdk::synthesis(
                &input[start..end],
                &coefficients,
                gain,
                &mut expected_state,
                &mut expected[start..end],
                false,
            );
            assert_eq!(
                output[start..end],
                expected[start..end],
                "order {ORDER}, trial {trial}"
            );
            assert_eq!(state, expected_state, "order {ORDER}, trial {trial}");
        }
    }
}

#[test]
fn order16_synthesis_matches_specialized_sdk_across_blocks() {
    let mut words = random_words(0x1c48_6b5a);
    for trial in 0..128 {
        let coefficients = core::array::from_fn(|index| match trial {
            0 => [i16::MIN, i16::MAX][index % 2],
            _ => (words.next().unwrap() >> 16) as i16,
        });
        let mut state = core::array::from_fn(|index| match trial {
            0 => [i32::MAX, i32::MIN][index % 2],
            _ => words.next().unwrap(),
        });
        let mut expected_state = state;
        for length in [0, 16, 48, 320] {
            let gain = if trial == 0 {
                i32::MAX
            } else {
                words.next().unwrap()
            };
            let input: [i16; 320] = core::array::from_fn(|_| (words.next().unwrap() >> 16) as i16);
            let mut output = [0; 320];
            let mut expected = [0; 320];
            synthesis::synthesis_order16(
                &input[..length],
                &coefficients,
                gain,
                &mut state,
                &mut output[..length],
            );
            sdk::synthesis(
                &input[..length],
                &coefficients,
                gain,
                &mut expected_state,
                &mut expected[..length],
                true,
            );
            assert_eq!(output, expected, "trial {trial}, length {length}");
            assert_eq!(state, expected_state, "trial {trial}, length {length}");
        }
    }
}
