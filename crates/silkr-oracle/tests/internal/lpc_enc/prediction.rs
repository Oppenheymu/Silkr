use super::{AlignedPcm, ORDERS, PCM_CAPACITY, fill_pcm, fixed, sdk, words};
use crate::codec::define::{MAX_FRAME_LENGTH, MAX_SUBFRAME_LENGTH, NB_SUBFR};
use crate::dsp::correlation;
use crate::lpc::{burg::modified_burg, nlsf::from_lpc::lpc_to_nlsf, reflection};
use alloc::vec;

#[test]
fn schur_and_step_up_match_sdk_across_both_precisions() {
    let mut random = words(0x71f1_6f27);
    let mut pcm = AlignedPcm([0; PCM_CAPACITY]);
    for order in ORDERS {
        let mut correlations = vec![0; order + 1];
        let mut q15 = vec![0; order];
        let mut expected_q15 = q15.clone();
        let mut q16 = vec![0; order];
        let mut expected_q16 = q16.clone();
        let mut q24 = vec![0; order];
        let mut expected_q24 = q24.clone();
        for trial in 0..256 {
            if trial >= 2 {
                let input = &mut pcm.0[..MAX_FRAME_LENGTH];
                fill_pcm(input, trial - 1, &mut random);
                correlation::autocorr(input, &mut correlations);
            } else {
                correlations[0] = if trial == 0 { 0 } else { i32::MIN };
            }
            assert_eq!(
                reflection::schur(&correlations, &mut q15),
                sdk::schur(&correlations, &mut expected_q15)
            );
            assert_eq!(q15, expected_q15, "schur order {order}, trial {trial}");
            assert_eq!(
                reflection::schur64(&correlations, &mut q16),
                sdk::schur64(&correlations, &mut expected_q16)
            );
            assert_eq!(q16, expected_q16, "schur64 order {order}, trial {trial}");

            for extreme in [false, true] {
                if extreme {
                    for (i, (low, high)) in q15.iter_mut().zip(&mut q16).enumerate() {
                        *high = random.next().unwrap();
                        *low = (*high >> 16) as i16;
                        if trial == 0 {
                            *low = if i.is_multiple_of(2) {
                                i16::MIN
                            } else {
                                i16::MAX
                            };
                            *high = if i.is_multiple_of(2) {
                                i32::MIN
                            } else {
                                i32::MAX
                            };
                        }
                    }
                }
                reflection::k2a(&q15, &mut q24);
                sdk::k2a(&q15, &mut expected_q24);
                assert_eq!(q24, expected_q24, "k2a order {order}, trial {trial}");
                reflection::k2a_q16(&q16, &mut q24);
                sdk::k2a_q16(&q16, &mut expected_q24);
                assert_eq!(q24, expected_q24, "k2a_q16 order {order}, trial {trial}");
            }
        }
    }
}

#[test]
fn burg_and_a2nlsf_match_sdk_including_expansion_and_fallback() {
    let mut random = words(0x3521_170a);
    let mut pcm = AlignedPcm([0; PCM_CAPACITY]);
    let noise = fixed::fix_const(2.5e-5_f32 as f64, 32);
    for order in ORDERS {
        let mut expanded = false;
        let mut fallback = false;
        for trial in 0..256 {
            let length = [40, 60, 80, MAX_SUBFRAME_LENGTH][trial % 4] + order;
            let count = [1, 2, NB_SUBFR][(trial / 4) % 3];
            let offset = trial % 2;
            let input = &mut pcm.0[offset..offset + length * count];
            fill_pcm(input, trial, &mut random);
            let mut coefficients = vec![0; order];
            let mut expected = coefficients.clone();
            let energy = modified_burg(input, length, noise, &mut coefficients);
            assert_eq!(
                Some(energy),
                sdk::modified_burg(input, length, noise, &mut expected),
                "Burg energy order {order}, trial {trial}"
            );
            assert_eq!(
                coefficients, expected,
                "Burg coefficients order {order}, trial {trial}"
            );

            for stress in [false, true] {
                if stress {
                    for coefficient in &mut coefficients {
                        *coefficient = (random.next().unwrap() >> 16) << (trial % 8);
                    }
                }
                expected.copy_from_slice(&coefficients);
                let before = coefficients.clone();
                let mut frequencies = vec![0; order];
                let mut reference = frequencies.clone();
                lpc_to_nlsf(&mut coefficients, &mut frequencies);
                assert_eq!(sdk::lpc_to_nlsf(&mut expected, &mut reference), Some(()));
                assert_eq!(
                    frequencies, reference,
                    "A2NLSF order {order}, trial {trial}"
                );
                assert_eq!(
                    coefficients, expected,
                    "A2NLSF expansion order {order}, trial {trial}"
                );
                expanded |= coefficients != before;
                let spacing = (1 << 15) / (order as i32 + 1);
                fallback |= coefficients != before
                    && frequencies
                        .iter()
                        .enumerate()
                        .all(|(i, &frequency)| frequency == (i as i32 + 1) * spacing);
            }
        }
        assert!(expanded && fallback, "order {order}");
    }
}
