use super::{COMPLEXITIES, History, RATES, Search, SignalType, check_search, frame_length};
use crate::codec::define::{MAX_PITCH_LAG_MS, MIN_PITCH_LAG_MS};
use crate::{InternalSampleRate, fixed};
use alloc::vec::Vec;

#[test]
fn search_matches_at_both_lag_limits() {
    for rate in RATES {
        let frame = frame_length(rate);
        let rate_khz = rate.hz() as usize / 1000;
        let min = MIN_PITCH_LAG_MS * rate_khz;
        let max = MAX_PITCH_LAG_MS * rate_khz;
        for (period, expected_index) in [(min, 0), (max, max - min)] {
            let pcm: Vec<_> = (0..2 * frame)
                .map(|i| {
                    let phase = core::f64::consts::TAU * (i % period) as f64 / period as f64;
                    (18000.0 * phase.sin() + 9000.0 * (2.0 * phase).sin()) as i16
                })
                .collect();
            for complexity in COMPLEXITIES {
                let actual = check_search(
                    &pcm,
                    History {
                        previous_lag: period as i32,
                        correlation_q15: 32000,
                    },
                    Search {
                        rate,
                        complexity,
                        threshold_q16: 45875,
                        threshold_q15: 11469,
                        for_ljc: false,
                    },
                );
                assert_eq!(actual.signal, SignalType::Voiced);
                assert!(
                    actual.lag_index.abs_diff(expected_index) <= 2,
                    "{rate:?}, {complexity:?}, period {period}, index {}",
                    actual.lag_index
                );
            }
        }
    }
}

pub(super) fn noise(seed: i32) -> impl Iterator<Item = i16> {
    core::iter::successors(Some(seed), |&word| Some(fixed::rand32(word)))
        .skip(1)
        .map(|word| (word >> 16) as i16)
}

pub(super) fn pcm(
    length: usize,
    kind: usize,
    variant: usize,
    rate: InternalSampleRate,
    random: &mut impl Iterator<Item = i16>,
) -> Vec<i16> {
    let amplitude = [32.0, 1024.0, 16000.0, 30000.0][variant % 4];
    (0..length)
        .map(|i| {
            let time = i as f64 / f64::from(rate.hz());
            let angle = core::f64::consts::TAU * time * (90.0 + (variant * 19) as f64);
            match kind {
                0 => random.next().unwrap() >> (variant % 4),
                1 => {
                    (amplitude
                        * (angle.sin() + 0.27 * (2.0 * angle).sin() + 0.12 * (3.0 * angle).sin()))
                        as i16
                }
                2 => {
                    (amplitude * (angle + core::f64::consts::TAU * 2200.0 * time * time).sin())
                        as i16
                }
                _ => 0,
            }
        })
        .collect()
}
