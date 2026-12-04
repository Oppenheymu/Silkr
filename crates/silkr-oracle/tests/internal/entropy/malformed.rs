use super::parameters::{compare_metadata, frame_params, sdk_frame};
use super::{InternalSampleRate, random, sdk};
use crate::codec::{
    define::{MAX_FRAME_LENGTH, MAX_FRAMES_PER_PACKET, MAX_PACKET_BYTES, frame_length},
    params::FrameTermination,
};
use crate::entropy::{parameters::ParameterDecoder, range::RangeError};
use alloc::{vec, vec::Vec};

fn compare_packet_status(packet: &[u8]) -> i32 {
    let (native, status) = sdk::decode_parameters(packet);
    let result: Result<(), RangeError> = (|| {
        let mut decoder = ParameterDecoder::new(packet)?;
        let mut pulses = [0; MAX_FRAME_LENGTH];
        let mut count = 0;
        loop {
            let result = decoder.decode_frame(&mut pulses);
            if let Err(error) = result {
                assert_eq!(count, native.len());
                assert_eq!(decoder.decode_frame(&mut pulses), Err(error));
            }
            let frame = result?;
            compare_metadata(&frame, &native[count], count == 0);
            count += 1;
            if frame.termination != FrameTermination::More {
                assert_eq!(count, native.len());
                return Ok(());
            }
        }
    })();
    assert_eq!(
        result.err().map_or(0, |error| error as i32),
        status,
        "{packet:02x?}"
    );
    status
}

#[test]
fn truncated_and_malformed_payloads_match_sdk_status() {
    let mut seed = 0x73b4_129a;
    let rate = InternalSampleRate::Hz8000;
    let frame = frame_params(rate, 0, 0, &mut seed);
    let excitation = vec![1; frame_length(rate)];
    let packet =
        sdk::encode_parameters(8, &[sdk_frame(&frame, FrameTermination::Last)], &excitation)
            .unwrap();
    assert_eq!(compare_packet_status(&packet), 0);
    for end in 0..packet.len() {
        assert_ne!(compare_packet_status(&packet[..end]), 0);
    }
    let mut trailing = packet.clone();
    trailing.push(0);
    assert_eq!(
        compare_packet_status(&trailing),
        RangeError::DecoderCheckFailed as i32
    );
    assert_eq!(
        compare_packet_status(&[0; MAX_PACKET_BYTES + 1]),
        RangeError::PayloadTooLong as i32
    );
    assert_eq!(
        compare_packet_status(&[u8::MAX; 4]),
        RangeError::CdfOutOfRange as i32
    );

    for length in 1..=64 {
        for _ in 0..12 {
            let random_packet: Vec<_> = (0..length).map(|_| random(&mut seed, 256) as u8).collect();
            compare_packet_status(&random_packet);
        }
    }
}

#[test]
fn invalid_frame_termination_matches_sdk_status() {
    let mut seed = 0x318f_820e;
    let rate = InternalSampleRate::Hz8000;
    let samples = frame_length(rate);
    for termination in [
        FrameTermination::More,
        FrameTermination::LbrrPrevious,
        FrameTermination::LbrrTwoBack,
    ] {
        let frame = frame_params(rate, 0, 0, &mut seed);
        let packet =
            sdk::encode_parameters(8, &[sdk_frame(&frame, termination)], &vec![0; samples])
                .unwrap();
        assert_eq!(
            compare_packet_status(&packet),
            RangeError::DecoderCheckFailed as i32
        );
    }
    let frames: Vec<_> = (0..MAX_FRAMES_PER_PACKET)
        .map(|i| sdk_frame(&frame_params(rate, 0, i, &mut seed), FrameTermination::More))
        .collect();
    let mut packet = sdk::encode_parameters(8, &frames, &vec![0; samples * frames.len()]).unwrap();
    packet.push(0);
    assert_eq!(
        compare_packet_status(&packet),
        RangeError::DecoderCheckFailed as i32
    );
}
