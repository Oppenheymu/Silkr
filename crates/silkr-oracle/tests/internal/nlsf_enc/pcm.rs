use super::{
    CB1_10, CB1_16, Codebook, Complexity, InternalSampleRate, SignalType, WIDE_RATES,
    assert_quantized, evenly_spaced, quantizer, sdk, sdk_settings, words,
};
use crate::codec::define::{NB_SUBFR, frame_length};
use crate::lpc::find::find_lpc;
use alloc::vec;

#[test]
fn find_lpc_and_quantization_match_on_history_prefixed_pcm() {
    check_pcm(InternalSampleRate::Hz8000, &CB1_10);
    for rate in WIDE_RATES {
        check_pcm(rate, &CB1_16);
    }
}

fn check_pcm<const ORDER: usize>(rate: InternalSampleRate, book: &Codebook<ORDER>) {
    let mut random = words(0x1ec7_313f);
    let samples = frame_length(rate);
    let hop = samples / NB_SUBFR;
    let length = hop + ORDER;
    let hz = f64::from(rate.hz());
    let mut previous = evenly_spaced();
    let mut returned_blends = [false; 5];
    let mut history = [0; ORDER];
    for trial in 0usize..80 {
        let mut pcm = vec![0; samples + ORDER];
        pcm[..ORDER].copy_from_slice(&history);
        for (n, sample) in pcm[ORDER..].iter_mut().enumerate() {
            *sample = match trial {
                0 => 0,
                1 if n == 0 => i16::MIN,
                1 => 0,
                2 => i16::MAX,
                3 if n.is_multiple_of(2) => i16::MIN,
                3 => i16::MAX,
                _ if trial.is_multiple_of(4) => (random.next().unwrap() >> 16) as i16,
                _ => {
                    let frequency = (120 + (trial % 7) * 70) as f64;
                    let angle = core::f64::consts::TAU * n as f64 * frequency / hz;
                    (16000.0 * angle.sin() + 3000.0 * (2.0 * angle).sin()) as i16
                }
            };
        }
        history.copy_from_slice(&pcm[samples..]);
        let mut input = vec![0; NB_SUBFR * length];
        for (i, subframe) in input.chunks_exact_mut(length).enumerate() {
            subframe.copy_from_slice(&pcm[i * hop..i * hop + length]);
        }
        for enabled in [false, true] {
            let (frequencies, blend) = find_lpc(&input, length, &previous, enabled);
            assert_eq!(
                Some((frequencies, blend)),
                sdk::find_lpc(&input, length, &previous, enabled),
                "{rate:?}, trial {trial}, interpolation {enabled}"
            );
            if enabled {
                returned_blends[blend] = true;
                let settings = quantizer::Settings {
                    signal: SignalType::Unvoiced,
                    complexity: Complexity::High,
                    speech_activity_q8: 128,
                    sparseness_q8: 64,
                    use_interpolation: true,
                    interpolation_q2: blend,
                    first_frame_after_reset: trial == 0,
                };
                let (quantized, coefficients) =
                    quantizer::process(&frequencies, &previous, book, settings);
                let (expected, sdk_coefficients) = sdk::process(
                    &frequencies,
                    &previous,
                    (rate.hz() / 1000) as i32,
                    sdk_settings(settings),
                );
                assert_quantized(&quantized, &expected);
                assert_eq!(coefficients, sdk_coefficients);
                previous = quantized.frequencies_q15;
            } else {
                assert_eq!(blend, 4);
            }
        }
    }
    assert!(
        returned_blends[4] && returned_blends[..4].contains(&true),
        "{rate:?}: {returned_blends:?}"
    );
}
