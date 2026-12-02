use silkr_core::{InternalSampleRate, fixed, tables};
use silkr_sys::oracle::entropy as sdk;

// Compile the private production sources until the Rust codec consumes them.
#[expect(
    dead_code,
    reason = "entropy tests compile only the packet coding consumers of shared limits"
)]
#[path = "../src/codec/mod.rs"]
mod codec;
#[path = "../src/entropy/mod.rs"]
mod entropy;
#[path = "entropy/malformed.rs"]
mod malformed;
#[path = "entropy/parameters.rs"]
mod parameters;
#[path = "entropy/range.rs"]
mod range;

use codec::{
    define::{
        MAX_FRAME_LENGTH, MAX_PACKET_BYTES, MAX_PULSES, N_RATE_LEVELS,
        SHELL_CODEC_FRAME_LENGTH as BLOCK_LEN,
    },
    state::SignalType,
};
use entropy::{
    pulses,
    range::{RangeDecoder, RangeEncoder, RangeError},
    shell::{self, Shell},
    signs,
};

fn random(seed: &mut i32, count: usize) -> usize {
    *seed = fixed::rand32(*seed);
    ((*seed as u32 >> 8) as usize) % count
}

#[test]
fn shell_matches_sdk_for_all_totals_and_boundary_splits() {
    let mut seed = 0x374d_2c91;
    for total in 0..=MAX_PULSES {
        for trial in 0..35 {
            let mut input = [0; BLOCK_LEN];
            for i in 0..total {
                let start = if trial == 0 {
                    i % BLOCK_LEN
                } else {
                    random(&mut seed, BLOCK_LEN)
                };
                for j in 0..BLOCK_LEN {
                    let index = (start + j) % BLOCK_LEN;
                    input[index] += 1;
                    if Shell::new(&input).fits() {
                        break;
                    }
                    input[index] -= 1;
                }
            }
            let shell = Shell::new(&input);
            assert_eq!(shell.total(), total);
            let (expected, expected_pulses) = sdk::shell(&input.map(i32::from)).unwrap();
            let mut output = [0; 32];
            let mut encoder = RangeEncoder::new(&mut output);
            shell.encode(&mut encoder).unwrap();
            let len = encoder.finish().unwrap();
            assert_eq!(&output[..len], expected);
            let mut decoder = RangeDecoder::new(&expected).unwrap();
            let mut decoded = [-1; BLOCK_LEN];
            shell::decode(&mut decoder, total, &mut decoded).unwrap();
            decoder.check_padding().unwrap();
            assert_eq!(decoded, expected_pulses);
            assert_eq!(decoded, input.map(i32::from));
        }
    }
    let mut decoder = RangeDecoder::new(&[]).unwrap();
    assert_eq!(
        shell::decode(&mut decoder, MAX_PULSES + 1, &mut [0; BLOCK_LEN]),
        Err(RangeError::CdfOutOfRange)
    );
}

#[test]
fn signs_match_sdk_for_each_probability_model() {
    let mut seed = 0x291d_827c;
    let mut input = [0; MAX_FRAME_LENGTH];
    for pulse in &mut input[3..] {
        *pulse = random(&mut seed, 256) as i8;
    }
    input[..3].copy_from_slice(&[i8::MIN, 0, i8::MAX]);
    for signal in [SignalType::Voiced, SignalType::Unvoiced] {
        for offset in [false, true] {
            for rate in 0..N_RATE_LEVELS - 1 {
                let (expected, expected_signs) =
                    sdk::signs(&input, signal == SignalType::Unvoiced, offset, rate).unwrap();
                let mut output = [0; MAX_PACKET_BYTES];
                let mut encoder = RangeEncoder::new(&mut output);
                signs::encode(&mut encoder, &input, signal, offset, rate).unwrap();
                let len = encoder.finish().unwrap();
                assert_eq!(&output[..len], expected);
                let mut decoder = RangeDecoder::new(&expected).unwrap();
                let mut decoded = input.map(|pulse| i32::from(pulse).abs());
                signs::decode(&mut decoder, &mut decoded, signal, offset, rate).unwrap();
                decoder.check_padding().unwrap();
                assert_eq!(decoded.as_slice(), expected_signs);
                assert_eq!(decoded, input.map(i32::from));
            }
        }
    }
}

#[test]
fn pulses_match_sdk_for_silence_sparse_dense_and_extreme_excitation() {
    let mut seed = 0x5c6d_1eab;
    for length in [0, BLOCK_LEN, 160, 240, 320, 480] {
        for trial in 0..40 {
            let signal = if trial & 1 == 0 {
                SignalType::Voiced
            } else {
                SignalType::Unvoiced
            };
            let offset = trial & 2 != 0;
            let unvoiced = signal == SignalType::Unvoiced;
            let input: Vec<_> = (0..length)
                .map(|i| match trial / 4 {
                    0 => 0,
                    1 => [i8::MIN, i8::MAX][i % 2],
                    2 => (random(&mut seed, 5) as i8) - 2,
                    _ => (random(&mut seed, 3 << (trial / 8)) as i8) - 3,
                })
                .collect();
            let expected = sdk::encode_pulses(&input, unvoiced, offset).unwrap();
            let mut output = [0; MAX_PACKET_BYTES];
            let mut encoder = RangeEncoder::new(&mut output);
            let level = pulses::encode(&mut encoder, &input, signal, offset).unwrap();
            let len = encoder.finish().unwrap();
            assert_eq!(&output[..len], expected, "length {length}, trial {trial}");
            let (expected_pulses, expected_level) =
                sdk::decode_pulses(&expected, length, unvoiced, offset).unwrap();
            let mut decoder = RangeDecoder::new(&expected).unwrap();
            let mut actual = vec![0; length];
            assert_eq!(
                pulses::decode(&mut decoder, &mut actual, signal, offset),
                Ok(level)
            );
            decoder.check_padding().unwrap();
            assert_eq!(level, expected_level as usize);
            assert_eq!(actual, expected_pulses);
            assert!(actual.iter().copied().eq(input.into_iter().map(i32::from)));
        }
    }
}

#[test]
fn excess_pulse_escapes_and_amplitudes_report_sdk_errors() {
    use tables::{
        misc::LSB_CDF,
        pulses::{PULSES_PER_BLOCK_CDF, RATE_LEVELS_CDF},
    };

    let escape = MAX_PULSES + 1;
    let signal = SignalType::Voiced;
    for shifts in [7, 8] {
        let mut output = [0; 64];
        let mut encoder = RangeEncoder::new(&mut output);
        encoder
            .encode(0, &RATE_LEVELS_CDF[signal as usize])
            .unwrap();
        encoder.encode(escape, &PULSES_PER_BLOCK_CDF[0]).unwrap();
        let cdf = &PULSES_PER_BLOCK_CDF[N_RATE_LEVELS - 1];
        for _ in 1..shifts {
            encoder.encode(escape, cdf).unwrap();
        }
        encoder.encode(1, cdf).unwrap();
        let mut block = [0; BLOCK_LEN];
        block[0] = 1;
        Shell::new(&block).encode(&mut encoder).unwrap();
        for i in 0..BLOCK_LEN * shifts {
            encoder
                .encode(usize::from(i == shifts - 1), &LSB_CDF)
                .unwrap();
        }
        let len = encoder.finish().unwrap();
        let payload = &output[..len];
        let mut decoder = RangeDecoder::new(payload).unwrap();
        let error = RangeError::DecoderCheckFailed;
        assert_eq!(
            sdk::decode_pulses(payload, BLOCK_LEN, false, false),
            Err(error as i32)
        );
        assert_eq!(
            pulses::decode(&mut decoder, &mut [0; BLOCK_LEN], signal, false),
            Err(error)
        );
        assert_eq!(decoder.check_padding(), Err(error));
    }
}
