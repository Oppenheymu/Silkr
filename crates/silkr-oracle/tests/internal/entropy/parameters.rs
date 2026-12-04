use super::{InternalSampleRate, random, sdk, tables};
use crate::codec::{
    define::{
        MAX_FRAME_LENGTH, MAX_FRAMES_PER_PACKET, MAX_PACKET_BYTES, NLSF_MSVQ_MAX_CB_STAGES,
        frame_length,
    },
    params::{DecodeParameters, EncodeParameters, FrameTermination, VoicedParameters},
};
use crate::entropy::{
    parameters::{ParameterDecoder, ParameterEncoder},
    range::RangeError,
};
use alloc::{vec, vec::Vec};

const RATES: [InternalSampleRate; 4] = [
    InternalSampleRate::Hz8000,
    InternalSampleRate::Hz12000,
    InternalSampleRate::Hz16000,
    InternalSampleRate::Hz24000,
];

pub(super) fn frame_params(
    rate: InternalSampleRate,
    packet: usize,
    frame: usize,
    seed: &mut i32,
) -> EncodeParameters {
    fn path<const ORDER: usize>(
        book: &tables::nlsf::Codebook<ORDER>,
        seed: &mut i32,
        boundary: bool,
    ) -> [usize; NLSF_MSVQ_MAX_CB_STAGES] {
        core::array::from_fn(|index| {
            let Some(stage) = book.stage(index) else {
                return 0;
            };
            if boundary {
                stage.vectors_q15.len() - 1
            } else {
                random(seed, stage.vectors_q15.len())
            }
        })
    }

    let wide = rate != InternalSampleRate::Hz8000;
    let voiced = (packet + frame).is_multiple_of(2);
    let boundary = packet < 2;
    let periodicity = (packet + frame) % tables::ltp::GAIN_VECTORS_Q14.len();
    let ltp_size = tables::ltp::GAIN_VECTORS_Q14[periodicity].len();
    let lag_size = 16 * (rate.hz() as usize / 1000) + 1;
    let contour_size = if wide { 34 } else { 11 };
    EncodeParameters {
        quant_offset: (packet / 2 + frame).is_multiple_of(2),
        gain_indices: core::array::from_fn(|i| {
            let count = if i == 0 && frame == 0 { 64 } else { 45 };
            if boundary {
                (i % 2) * (count - 1)
            } else {
                random(seed, count)
            }
        }),
        nlsf_indices: match (wide, voiced) {
            (false, true) => path(&tables::nlsf::CB0_10, seed, boundary),
            (false, false) => path(&tables::nlsf::CB1_10, seed, boundary),
            (true, true) => path(&tables::nlsf::CB0_16, seed, boundary),
            (true, false) => path(&tables::nlsf::CB1_16, seed, boundary),
        },
        nlsf_interp_q2: (packet + frame) % 5,
        voiced: voiced.then(|| VoicedParameters {
            lag_index: if boundary {
                lag_size - 1
            } else {
                random(seed, lag_size)
            },
            contour_index: if boundary {
                0
            } else {
                random(seed, contour_size)
            },
            periodicity_index: periodicity,
            ltp_indices: core::array::from_fn(|_| {
                if boundary {
                    ltp_size - 1
                } else {
                    random(seed, ltp_size)
                }
            }),
            ltp_scale_index: (packet + frame) % 3,
        }),
        seed: (packet + frame) % 4,
        vad: packet % 3 != frame % 3,
    }
}

pub(super) fn sdk_frame(
    params: &EncodeParameters,
    termination: FrameTermination,
) -> sdk::EncodeFrame {
    let mut frame = sdk::EncodeFrame {
        signal: params.signal_type() as i32,
        offset: i32::from(params.quant_offset),
        gains: params.gain_indices.map(|index| index as i32),
        nlsf: params.nlsf_indices.map(|index| index as i32),
        interp: params.nlsf_interp_q2 as i32,
        seed: params.seed as i32,
        vad: i32::from(params.vad),
        termination: termination as i32,
        ..sdk::EncodeFrame::default()
    };
    if let Some(voiced) = params.voiced {
        frame.lag = voiced.lag_index as i32;
        frame.contour = voiced.contour_index as i32;
        frame.periodicity = voiced.periodicity_index as i32;
        frame.ltp = voiced.ltp_indices.map(|index| index as i32);
        frame.scale = voiced.ltp_scale_index as i32;
    }
    frame
}

pub(super) fn compare_metadata(
    actual: &DecodeParameters,
    expected: &sdk::DecodeFrame,
    first: bool,
) {
    assert_eq!(actual.rate.hz() as i32, expected.rate * 1000);
    assert_eq!(actual.indices.signal_type() as i32, expected.signal);
    assert_eq!(actual.indices.quant_offset, expected.offset != 0);
    assert_eq!(actual.indices.seed as i32, expected.seed);
    assert_eq!(actual.indices.vad, expected.vad != 0);
    assert_eq!(actual.rate_level as i32, expected.rate_level);
    assert_eq!(actual.termination as i32, expected.termination);
    assert_eq!(actual.bytes_left as i32, expected.bytes_left);
    assert_eq!(actual.interpolation_q2(first) as i32, expected.interp);
    let periodicity = actual
        .indices
        .voiced
        .map_or(0, |voiced| voiced.periodicity_index);
    assert_eq!(periodicity as i32, expected.periodicity);
    let (ltp, scale) = actual.ltp_q14();
    assert_eq!(ltp, expected.ltp_q14);
    assert_eq!(i32::from(scale), expected.ltp_scale_q14);
}

#[test]
fn parameter_packets_match_sdk_for_modes_bandwidths_and_redundancy() {
    let mut seed = 0x4a38_99f2;
    for rate in RATES {
        let frame_samples = frame_length(rate);
        let khz = rate.hz() as i32 / 1000;
        let redundancy = sdk::encode_pcm(khz, &vec![0; frame_samples]).unwrap();
        for packet in 0..30 {
            let count = 1 + packet % MAX_FRAMES_PER_PACKET;
            let last = match packet % 3 {
                0 => FrameTermination::Last,
                1 => FrameTermination::LbrrPrevious,
                _ => FrameTermination::LbrrTwoBack,
            };
            let input: Vec<_> = (0..count * frame_samples)
                .map(|i| match packet % 4 {
                    0 => 0,
                    1 if i % frame_samples == 0 => i8::MIN,
                    _ => match random(&mut seed, 9) {
                        0 => -2,
                        1 => 2,
                        _ => 0,
                    },
                })
                .collect();
            let mut output = [0; MAX_PACKET_BYTES];
            let mut rust = ParameterEncoder::new(rate, &mut output);
            let mut native = Vec::new();
            let mut source = Vec::new();
            for (frame, pulses) in input.chunks_exact(frame_samples).enumerate() {
                let params = frame_params(rate, packet, frame, &mut seed);
                let termination = if frame + 1 == count {
                    last
                } else {
                    FrameTermination::More
                };
                rust.encode_frame(&params, pulses, termination).unwrap();
                native.push(sdk_frame(&params, termination));
                source.push(params);
            }
            let len = rust.finish().unwrap();
            let mut expected = sdk::encode_parameters(khz, &native, &input).unwrap();
            assert_eq!(&output[..len], expected, "{rate:?}, packet {packet}");
            if last != FrameTermination::Last {
                expected.extend_from_slice(&redundancy);
            }

            let (frames, status) = sdk::decode_parameters(&expected);
            assert_eq!(status, 0, "{rate:?}, packet {packet}");
            assert_eq!(frames.len(), count);
            let mut decoder = ParameterDecoder::new(&expected).unwrap();
            let mut pulses = [i32::MIN; MAX_FRAME_LENGTH];
            for (i, frame) in frames.iter().enumerate() {
                let actual = decoder.decode_frame(&mut pulses).unwrap();
                compare_metadata(&actual, frame, i == 0);
                assert_eq!(actual.indices, source[i]);
                assert_eq!(pulses[..frame_samples], frame.pulses[..frame_samples]);
                assert!(
                    pulses[frame_samples..]
                        .iter()
                        .all(|&pulse| pulse == i32::MIN)
                );
                if i + 1 == count && last != FrameTermination::Last {
                    let tail = &expected[expected.len() - actual.bytes_left..];
                    assert_eq!(tail, redundancy);
                    assert_eq!(
                        ParameterDecoder::new(tail)
                            .unwrap()
                            .decode_frame(&mut pulses)
                            .unwrap()
                            .termination,
                        FrameTermination::Last
                    );
                }
            }
            assert_eq!(
                decoder.decode_frame(&mut pulses),
                Err(RangeError::DecoderCheckFailed)
            );
        }
    }
}

#[test]
fn packets_from_real_pcm_decode_and_reencode_byte_for_byte() {
    let mut seed = 0x139b_f207;
    for rate in RATES {
        let khz = rate.hz() as i32 / 1000;
        for pattern in 0..4 {
            let pcm: Vec<_> = (0..3 * frame_length(rate))
                .map(|i| match pattern {
                    0 => 0,
                    1 => {
                        ((i as f64 * core::f64::consts::TAU * 197.0 / f64::from(rate.hz())).sin()
                            * 24_000.0) as i16
                    }
                    2 => random(&mut seed, 65_536) as i16,
                    _ => [i16::MIN, i16::MAX][i % 2],
                })
                .collect();
            let packet = sdk::encode_pcm(khz, &pcm).unwrap();
            let (expected, status) = sdk::decode_parameters(&packet);
            assert_eq!(status, 0);
            assert_eq!(expected.len(), 3);
            let mut decoder = ParameterDecoder::new(&packet).unwrap();
            let mut output = [0; MAX_PACKET_BYTES];
            let mut pulses = [0; MAX_FRAME_LENGTH];
            let first = decoder.decode_frame(&mut pulses).unwrap();
            let mut encoder = ParameterEncoder::new(first.rate, &mut output);
            for (i, frame) in expected.iter().enumerate() {
                let actual = if i == 0 {
                    first
                } else {
                    decoder.decode_frame(&mut pulses).unwrap()
                };
                compare_metadata(&actual, frame, i == 0);
                assert_eq!(pulses, frame.pulses);
                let excitation: Vec<i8> = pulses[..frame_length(actual.rate)]
                    .iter()
                    .map(|&pulse| i8::try_from(pulse).unwrap())
                    .collect();
                encoder
                    .encode_frame(&actual.indices, &excitation, actual.termination)
                    .unwrap();
            }
            let len = encoder.finish().unwrap();
            assert_eq!(&output[..len], packet, "{rate:?}, PCM pattern {pattern}");
        }
    }
}
