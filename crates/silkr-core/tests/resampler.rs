use silkr_core::fixed;
use silkr_sys::oracle::resampler as sdk;

// Compile the private resampler for direct SDK parity checks.
#[path = "../src/resampler/mod.rs"]
mod resampler;

use resampler::{ResampleError, Resampler};

const COMMON_RATES: [i32; 7] = [8_000, 12_000, 16_000, 24_000, 32_000, 44_100, 48_000];
const CANARY: i16 = 0x5a3c;

fn mixed_pcm(rate: i32, frame: usize, len: usize, seed: &mut i32) -> Vec<i16> {
    (0..len)
        .map(|sample| match frame % 4 {
            0 => 0,
            1 => {
                let phase =
                    std::f64::consts::TAU * 997.0 * (frame * len + sample) as f64 / f64::from(rate);
                (phase.sin() * 30_000.0) as i16
            }
            2 => {
                *seed = fixed::rand32(*seed);
                (*seed >> 16) as i16
            }
            _ => {
                if (sample / 7 + frame).is_multiple_of(2) {
                    i16::MAX
                } else {
                    i16::MIN
                }
            }
        })
        .collect()
}

fn compare_chunk(
    rust: &mut Resampler,
    native: &mut sdk::Resampler,
    input: &[i16],
    context: impl core::fmt::Display,
) -> usize {
    let len = rust.output_len(input.len()).unwrap();
    let mut actual = vec![CANARY; len + 8];
    let mut expected = actual.clone();
    assert_eq!(native.process(input, &mut expected), Some(len), "{context}");
    assert_eq!(rust.process(input, &mut actual), Ok(len), "{context}");
    for (sample, (actual, expected)) in actual.into_iter().zip(expected).enumerate() {
        assert_eq!(actual, expected, "{context}, sample {sample}");
    }
    len
}

#[test]
fn common_rate_pairs_match_sdk_for_twenty_consecutive_frames() {
    for input_rate in COMMON_RATES {
        for output_rate in COMMON_RATES {
            let mut actual = Resampler::new(input_rate, output_rate).unwrap();
            let mut expected = sdk::Resampler::new(input_rate, output_rate).unwrap();
            let mut seed = 0x3b7c_945d;
            for frame in 0..20 {
                let input = mixed_pcm(input_rate, frame, (input_rate / 50) as usize, &mut seed);
                let context = format_args!("{input_rate} to {output_rate}, frame {frame}");
                let len = compare_chunk(&mut actual, &mut expected, &input, context);
                assert_eq!(len, (output_rate / 50) as usize, "{context}");
            }
        }
    }
}

#[test]
fn extended_rate_pairs_match_sdk_with_all_pre_and_post_stages() {
    let rates = [8_000, 44_100, 48_000, 88_200, 96_000, 176_400, 192_000];
    for input_rate in rates {
        for output_rate in rates {
            let mut actual = Resampler::new(input_rate, output_rate).unwrap();
            let mut expected = sdk::Resampler::new(input_rate, output_rate).unwrap();
            let mut seed = 0x4826_79bd;
            for frame in 0..8 {
                let input = mixed_pcm(input_rate, frame, (input_rate / 50) as usize, &mut seed);
                let context = format_args!("{input_rate} to {output_rate}, frame {frame}");
                let len = compare_chunk(&mut actual, &mut expected, &input, context);
                assert_eq!(len, (output_rate / 50) as usize, "{context}");
            }
        }
    }
}

#[test]
fn short_chunks_and_filter_clear_match_sdk() {
    for (input_rate, output_rate) in [
        (8_000, 8_000),
        (8_000, 16_000),
        (12_000, 48_000),
        (44_100, 8_000),
        (48_000, 8_000),
        (44_100, 11_025),
        (44_025, 29_350),
        (96_000, 44_100),
        (96_000, 192_000),
        (192_000, 32_000),
        (192_000, 176_400),
    ] {
        let mut actual = Resampler::new(input_rate, output_rate).unwrap();
        let mut expected = sdk::Resampler::new(input_rate, output_rate).unwrap();
        let mut fresh = sdk::Resampler::new(input_rate, output_rate).unwrap();
        let mut seed = 0x27d4_166b;
        for len in [0, 1, 3, 7, 16, 439, 441, 479, 480, 481, 961, 1925] {
            let input = mixed_pcm(input_rate, 2 + len % 2, len, &mut seed);
            compare_chunk(
                &mut actual,
                &mut expected,
                &input,
                format_args!("{input_rate} to {output_rate}, length {len}"),
            );
        }
        actual = Resampler::new(input_rate, output_rate).unwrap();
        expected.clear();
        let input = mixed_pcm(input_rate, 2, input_rate as usize / 50, &mut seed);
        compare_chunk(&mut actual, &mut expected, &input, "after reset");
        actual = Resampler::new(input_rate, output_rate).unwrap();
        compare_chunk(&mut actual, &mut fresh, &input, "fresh state");
    }
}

#[test]
fn invalid_rates_and_batches_leave_filter_delays_unchanged() {
    for rate in [i32::MIN, 7_999, 192_001, i32::MAX] {
        assert_eq!(
            Resampler::new(rate, 8_000).err(),
            Some(ResampleError::InvalidRate)
        );
        assert_eq!(
            Resampler::new(8_000, rate).err(),
            Some(ResampleError::InvalidRate)
        );
        assert!(sdk::Resampler::new(rate, 8_000).is_none());
        assert!(sdk::Resampler::new(8_000, rate).is_none());
    }
    let mut actual = Resampler::new(128_000, 192_000).unwrap();
    let mut expected = sdk::Resampler::new(128_000, 192_000).unwrap();
    let mut seed = 0x6f8c_21ad;
    let input = mixed_pcm(128_000, 2, 2560, &mut seed);
    compare_chunk(&mut actual, &mut expected, &input, "before rejected calls");
    let mut output = [CANARY; 8];
    assert_eq!(
        actual.process(&[i16::MAX; 3], &mut output),
        Err(ResampleError::InvalidBatch)
    );
    assert_eq!(expected.process(&[i16::MAX; 3], &mut output), None);
    assert_eq!(
        actual.process(&input, &mut output),
        Err(ResampleError::OutputTooSmall)
    );
    assert_eq!(expected.process(&input, &mut output), None);
    assert_eq!(output, [CANARY; 8]);
    compare_chunk(&mut actual, &mut expected, &input, "after rejected calls");
    assert_eq!(
        actual.output_len(usize::MAX / 1280 * 1280),
        Err(ResampleError::LengthOverflow)
    );
    assert_eq!(
        Resampler::new(8_000, 48_000)
            .unwrap()
            .output_len(usize::MAX),
        Err(ResampleError::LengthOverflow)
    );
}

type Decimate<const N: usize> = fn(&mut [i32; N], &mut [i16], &[i16]);

fn compare_decimator<const N: usize>(
    rust: Decimate<N>,
    native: Decimate<N>,
    numerator: usize,
    denominator: usize,
) {
    let mut seed = 0x7254_66e1;
    for initial in [
        [0; N],
        core::array::from_fn(|i| [i32::MIN, i32::MAX][i % 2]),
    ] {
        let mut actual_state = initial;
        let mut expected_state = initial;
        for (frame, len) in [0, 1, 2, 3, 7, 479, 480, 481, 960, 1001]
            .into_iter()
            .enumerate()
        {
            let input = mixed_pcm(24_000, frame, len, &mut seed);
            let mut actual = vec![CANARY; len / denominator * numerator + 2];
            let mut expected = actual.clone();
            rust(&mut actual_state, &mut actual, &input);
            native(&mut expected_state, &mut expected, &input);
            assert_eq!(
                actual, expected,
                "length {len}, ratio {numerator}/{denominator}"
            );
            assert_eq!(
                actual_state, expected_state,
                "length {len}, ratio {numerator}/{denominator}"
            );
        }
    }
}

#[test]
fn standalone_decimators_match_sdk_samples_and_carried_state() {
    compare_decimator(resampler::down::down2, sdk::down2, 1, 2);
    compare_decimator(resampler::down::down2_3, sdk::down2_3, 2, 3);
    compare_decimator(resampler::down::down3, sdk::down3, 1, 3);
}
