use super::{AlignedPcm, ORDERS, PCM_CAPACITY, fill_pcm, sdk, words};
use crate::codec::define::{LTP_ORDER, MAX_SUBFRAME_LENGTH};
use crate::dsp::{correlation, linear_solver::solve_ldl};
use alloc::vec;

#[test]
fn autocorrelations_match_sdk_with_warping_and_short_windows() {
    let mut random = words(0x5198_52ad);
    let mut pcm = AlignedPcm([0; PCM_CAPACITY]);
    for order in ORDERS {
        for trial in 0..160 {
            let length = [1, 7, 80, 160, 240, 480][trial % 6];
            let start = (trial / 2) % 2;
            let input = &mut pcm.0[start..start + length];
            fill_pcm(input, trial, &mut random);
            let mut actual = vec![i32::MIN; order + 1];
            let mut expected = actual.clone();
            assert_eq!(
                correlation::autocorr(input, &mut actual),
                sdk::autocorr(input, &mut expected)
            );
            assert_eq!(actual, expected, "autocorr order {order}, trial {trial}");
            assert!(
                actual[(order + 1).min(length)..]
                    .iter()
                    .all(|&word| word == i32::MIN)
            );

            for warp in [0, 9830, i16::MIN, i16::MAX] {
                assert_eq!(
                    correlation::warped_autocorr(input, warp, &mut actual),
                    sdk::warped_autocorr(input, warp, &mut expected)
                );
                assert_eq!(
                    actual, expected,
                    "warped order {order}, warp {warp}, trial {trial}"
                );
            }
        }
    }
}

#[test]
fn lagged_correlations_match_sdk_with_headroom_and_shift_floors() {
    let mut random = words(0x2d43_b292);
    let mut pcm = AlignedPcm([0; PCM_CAPACITY]);
    let mut target = [0; MAX_SUBFRAME_LENGTH];
    for order in [LTP_ORDER, ORDERS[0], ORDERS[1]] {
        for trial in 0..192 {
            let length = [1, 9, 40, 80, 120][trial % 5];
            let headroom = [0, 2, 6, 10][(trial / 2) % 4];
            let floor = [0, 3, 12][(trial / 3) % 3];
            let offset = trial % 2;
            let input = &mut pcm.0[offset..offset + length + order - 1];
            fill_pcm(input, trial, &mut random);
            fill_pcm(&mut target[..length], trial, &mut random);
            let mut actual = vec![0; order * order];
            let mut expected = actual.clone();
            let shift =
                correlation::corr_matrix(input, length, order, headroom, floor, &mut actual);
            assert_eq!(
                shift,
                sdk::corr_matrix(input, length, order, headroom, floor, &mut expected)
            );
            assert_eq!(actual, expected, "matrix order {order}, trial {trial}");
            for shift in [0, shift, 31] {
                let mut actual = vec![0; order];
                let mut expected = actual.clone();
                correlation::corr_vector(input, &target[..length], shift, &mut actual);
                sdk::corr_vector(input, &target[..length], shift, &mut expected);
                assert_eq!(
                    actual, expected,
                    "vector order {order}, shift {shift}, trial {trial}"
                );
            }
        }
    }
}

#[test]
fn regularization_and_ldl_match_sdk_including_diagonal_loading() {
    let mut random = words(0x61e6_e648);
    for order in [LTP_ORDER, ORDERS[0], ORDERS[1]] {
        let mut matrix = vec![0; order * order];
        for noise in [0, 1, i32::MAX, i32::MIN, -512] {
            for word in &mut matrix {
                *word = random.next().unwrap();
            }
            matrix[0] = i32::MAX;
            let mut expected = matrix.clone();
            let mut energy = i32::MIN;
            let mut expected_energy = energy;
            correlation::regularize(&mut matrix, &mut energy, noise, order);
            sdk::regularize(&mut expected, &mut expected_energy, noise, order);
            assert_eq!(
                (matrix.as_slice(), energy),
                (expected.as_slice(), expected_energy)
            );
        }

        for trial in 0..192 {
            let mut target = vec![0; order];
            for (row, target) in target.iter_mut().enumerate() {
                *target = match trial {
                    0 => 0,
                    2 if row.is_multiple_of(2) => i32::MIN,
                    2 => i32::MAX,
                    _ => random.next().unwrap() >> 12,
                };
                for col in 0..=row {
                    let value = match trial {
                        0 => 0,
                        1 => (1 << 25) + i32::from(row == col),
                        2 => i32::from(row == col) << 30,
                        _ if row == col => (1 << 25) + (random.next().unwrap() >> 8),
                        _ => random.next().unwrap() >> 13,
                    };
                    matrix[row * order + col] = value;
                    matrix[col * order + row] = value;
                }
            }
            let mut actual = matrix.clone();
            let mut expected = matrix.clone();
            let mut solution = vec![0; order];
            let mut reference = solution.clone();
            assert_eq!(
                sdk::solve_ldl(&mut expected, &target, &mut reference),
                Some(())
            );
            assert_eq!(solve_ldl(&mut actual, &target, &mut solution), Some(()));
            assert_eq!(
                actual, expected,
                "loaded matrix order {order}, trial {trial}"
            );
            assert_eq!(solution, reference, "solution order {order}, trial {trial}");
            if trial <= 1 {
                assert_ne!(actual, matrix, "expected diagonal loading");
            }
        }
    }
}
