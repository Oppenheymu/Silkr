use super::{Pcm, SignalType, compare_gains, gain_settings, noise, sdk};
use crate::codec::define::{LTP_ORDER, NB_SUBFR};
use crate::encoder::prediction::{gains, ltp, residual};
use crate::tables::ltp::GAIN_VECTORS_Q14;
use alloc::{vec, vec::Vec};

#[test]
fn ltp_analysis_and_filter_match_on_noise_silence_and_full_scale_pcm() {
    let mut random = noise(0xa5fe_71d2_u32 as i32);
    let mut observed_shift = false;
    for (subframe, order) in [(40, 10), (60, 16), (80, 16), (120, 16)] {
        let frame = NB_SUBFR * subframe;
        let lags = [2, frame - order - 2, subframe + 1, subframe - 1];
        let weights_q15 = [1, 2047, 512, 1];
        for offset in 0..2 {
            for case in 0..16 {
                let mut samples = Pcm([0; 2 * 480 + 1]);
                let pcm = &mut samples.0[offset..offset + 2 * frame];
                for (i, sample) in pcm.iter_mut().enumerate() {
                    *sample = match case {
                        0 => 0,
                        1 => i16::MIN,
                        2 => [i16::MIN, i16::MAX][i % 2],
                        _ => random.next().unwrap() >> (case % 9),
                    };
                }
                let expected =
                    sdk::find_ltp(pcm, &lags.map(|lag| lag as i32), &weights_q15, subframe);
                let (actual, correlation_shifts) = ltp::analyze(pcm, &lags, &weights_q15, subframe);
                let label = (subframe, offset, case);
                assert_eq!(actual.taps_q14, expected.taps_q14, "{label:?}");
                assert_eq!(actual.weights, expected.weights, "{label:?}");
                assert_eq!(
                    correlation_shifts,
                    expected.shifts.map(|shift| shift as u32),
                    "{label:?}"
                );
                assert_eq!(actual.coding_gain_q7, expected.coding_gain_q7, "{label:?}");
                observed_shift |= correlation_shifts.iter().any(|&shift| shift > 0);

                let mut actual_pcm = vec![0; NB_SUBFR * (subframe + order)];
                let mut expected_pcm = actual_pcm.clone();
                let taps = if case == 2 {
                    [[i16::MIN; LTP_ORDER]; NB_SUBFR]
                } else {
                    actual.taps_q14
                };
                let inverse = [363, 16384, 3000, i16::MAX as i32];
                sdk::ltp_filter(
                    &mut expected_pcm,
                    pcm,
                    &taps,
                    &lags.map(|lag| lag as i32),
                    &inverse,
                    subframe,
                    order,
                );
                ltp::filter(
                    &mut actual_pcm,
                    pcm,
                    &taps,
                    &lags,
                    &inverse,
                    subframe,
                    order,
                );
                assert_eq!(actual_pcm, expected_pcm, "{label:?}");
            }
        }
    }
    assert!(observed_shift);
}

#[test]
fn quantization_selects_all_three_codebooks_and_matches_early_exit() {
    let mut matrices = ltp::Weights::default();
    for matrix in &mut matrices {
        for diagonal in matrix.iter_mut().step_by(LTP_ORDER + 1) {
            *diagonal = 1 << 18;
        }
    }
    let mut periods = [false; 3];
    let mut observed_early_exit = false;
    let mut random = noise(0x7119_da65);
    let vectors = GAIN_VECTORS_Q14
        .into_iter()
        .flatten()
        .copied()
        .chain((0..64).map(|_| core::array::from_fn(|_| random.next().unwrap() / 2)));
    for taps in vectors {
        let mut selected = [0; 2];
        for (low, picked) in [false, true].into_iter().zip(&mut selected) {
            let mut expected = [taps; NB_SUBFR];
            let mut actual = expected;
            let (period, indices) = sdk::quantize_ltp(&mut expected, &matrices, 5, low);
            let result = ltp::quantize(&mut actual, &matrices, 5, low);
            assert_eq!(
                result,
                (period as usize, indices.map(|index| index as usize))
            );
            assert_eq!(actual, expected);
            if !low {
                periods[period as usize] = true;
            }
            *picked = result.0;
        }
        observed_early_exit |= selected[0] != selected[1];
    }
    assert_eq!(periods, [true; 3]);
    assert!(observed_early_exit);
}

#[test]
fn ltp_scaling_matches_packet_boundaries_and_carries_high_pass_history() {
    let mut scales = [false; 3];
    let mut actual = ltp::ScaleHistory::default();
    let mut expected = sdk::History::default();
    for packet_loss in [0, 1, 3, 6, 10, 100] {
        for packet_size_ms in [20, 40, 100] {
            for frames_in_packet in [0, packet_size_ms / 20 - 1] {
                for coding_gain in [-243, 0, 160, 560, 900, 1792, 4096] {
                    let settings = sdk::Settings {
                        rate_khz: 16,
                        complexity: 2,
                        packet_size_ms,
                        packet_loss,
                        frames_in_packet,
                        first_frame: 0,
                    };
                    let (index, scale) = sdk::ltp_scale(&mut expected, coding_gain, settings);
                    let result = actual.update(
                        coding_gain,
                        packet_loss as usize,
                        packet_size_ms as usize,
                        frames_in_packet != 0,
                    );
                    assert_eq!(result, (index as usize, scale as i16));
                    assert_eq!(actual.high_pass_gain_q7, expected.high_pass_gain_q7);
                    assert_eq!(
                        actual.previous_coding_gain_q7,
                        expected.previous_coding_gain_q7
                    );
                    scales[index as usize] = true;
                    if frames_in_packet > 0 {
                        assert_eq!(index, 0);
                    }
                }
            }
        }
    }
    assert_eq!(scales, [true; 3]);
}

#[test]
fn residual_energies_match_on_both_lpc_orders_and_covariance_limits() {
    let mut random = noise(0x3a9e_0cf2);
    for order in 1..=16 {
        for coefficient_q in [1, 8, 14, 15] {
            let coefficients: Vec<_> = random.by_ref().take(order).collect();
            let matrix: Vec<_> = (0..order * order)
                .map(|i| {
                    if i % (order + 1) == 0 {
                        1 << 23
                    } else {
                        i32::from(random.next().unwrap()) << 4
                    }
                })
                .collect();
            let vector: Vec<_> = random.by_ref().take(order).map(i32::from).collect();
            for energy in [0, 1, 1 << 27, i32::MAX] {
                let expected =
                    sdk::covariance_energy(&coefficients, &matrix, &vector, energy, coefficient_q);
                assert_eq!(
                    residual::covariance_energy(
                        &coefficients,
                        &matrix,
                        &vector,
                        energy,
                        coefficient_q
                    ),
                    expected
                );
            }
        }
    }

    assert_eq!(
        residual::covariance_energy(&[i16::MIN], &[0], &[0], 0, 14),
        1
    );
    assert_eq!(
        residual::covariance_energy(&[0], &[0], &[0], i32::MAX, 14),
        i32::MAX >> 1
    );
    check_lpc_energy::<10>(&mut random, 40);
    check_lpc_energy::<16>(&mut random, 120);
}

fn check_lpc_energy<const ORDER: usize>(random: &mut impl Iterator<Item = i16>, subframe: usize) {
    for case in 0..16 {
        let mut input: Vec<_> = random.take(NB_SUBFR * (subframe + ORDER)).collect();
        if case == 0 {
            input.fill(0);
        } else if case == 1 {
            input.fill(i16::MIN);
        }
        let coefficients: [[i16; ORDER]; 2] =
            core::array::from_fn(|_| core::array::from_fn(|_| random.next().unwrap() >> 4));
        let gains = [4, 180, 19, 73];
        let (energy, q) = sdk::lpc_energy(&input, &coefficients, &gains, subframe);
        assert_eq!(
            residual::lpc_energy(&input, &coefficients, &gains, subframe),
            residual::Energies { values: energy, q },
            "{ORDER}, {case}"
        );
    }
}

#[test]
fn gain_limiting_matches_at_q_and_gain_boundaries() {
    for (signal_index, signal) in [SignalType::Voiced, SignalType::Unvoiced]
        .into_iter()
        .enumerate()
    {
        for conditional in [0, 1] {
            for (case, energy_q) in [[-31, -16, -2, -1], [0, 1, 31, 32], [35, -12, 6, 0]]
                .into_iter()
                .enumerate()
            {
                let settings = sdk::Settings {
                    rate_khz: 24,
                    complexity: 2,
                    packet_size_ms: 40,
                    packet_loss: 0,
                    frames_in_packet: conditional,
                    first_frame: 0,
                };
                let input = sdk::Input {
                    signal: signal_index as i32,
                    gains_q16: [65536, 1 << 22, 1 << 26, i32::MAX],
                    current_snr_q7: [9 << 7, 21 << 7, 38 << 7][case],
                    speech_activity_q8: 256,
                    input_tilt_q15: i16::MIN as i32,
                    input_quality_q14: 16384,
                    coding_quality_q14: 16384,
                    quant_offset: 1,
                    ..sdk::Input::default()
                };
                let prediction = sdk::Prediction {
                    coding_gain_q7: [0, 256, 17 << 7][case],
                    energies: [16, 1 << 18, 1023, 1 << 27],
                    energy_q,
                    ..sdk::Prediction::default()
                };
                let mut reference_index = 24;
                let mut actual_index = reference_index;
                let expected =
                    sdk::process_gains(settings, &input, &prediction, &mut reference_index);
                let actual = gains::process(
                    input.gains_q16,
                    residual::Energies {
                        values: prediction.energies,
                        q: energy_q,
                    },
                    120,
                    &mut actual_index,
                    true,
                    gain_settings(settings, &input, signal, prediction.coding_gain_q7),
                );
                compare_gains(actual, expected, (signal, case, conditional));
                assert_eq!(actual_index, reference_index);
            }
        }
    }
}
