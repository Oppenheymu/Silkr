use std::thread;

use silkr_core::{
    BitRate, Complexity, DecodeOptions, EncodeOptions, Encoder, Error, InternalSampleRate,
    MAX_FRAMES_PER_PACKET, PacketLossPercentage, SampleRate, decode_silk, encode_silk,
};

use super::{ALL_RATES, fill_random, stream_duration};

#[test]
fn extreme_rates_bitrates_options_and_pcm_boundaries_round_trip_cleanly() {
    for invalid_rate in [0, 7999, 8001, 22050, 96000, u32::MAX] {
        assert_eq!(
            SampleRate::try_from(invalid_rate),
            Err(Error::InvalidOption("sampleRate"))
        );
    }
    for invalid_internal in [0, 7999, 32000, 48000, u32::MAX] {
        assert_eq!(
            InternalSampleRate::try_from(invalid_internal),
            Err(Error::InvalidOption("maxInternalSampleRate"))
        );
    }
    for invalid_complexity in [3, 4, u32::MAX] {
        assert_eq!(
            Complexity::try_from(invalid_complexity),
            Err(Error::InvalidOption("complexity"))
        );
    }
    for invalid_bps in [0, 4999, 100_001, u32::MAX] {
        assert_eq!(
            BitRate::try_from(invalid_bps),
            Err(Error::InvalidOption("bitRate"))
        );
    }
    for invalid_loss in [101, 255, u32::MAX] {
        assert_eq!(
            PacketLossPercentage::try_from(invalid_loss),
            Err(Error::InvalidOption("packetLossPercentage"))
        );
    }
    assert_eq!(
        Encoder::with_packet_frames(EncodeOptions::default(), 0).err(),
        Some(Error::InvalidOption("framesPerPacket"))
    );
    assert_eq!(
        Encoder::with_packet_frames(EncodeOptions::default(), MAX_FRAMES_PER_PACKET + 1).err(),
        Some(Error::InvalidOption("framesPerPacket"))
    );

    let mut seed = 0x2026_1203u64;
    for sample_rate in ALL_RATES {
        let frame_samples = sample_rate.samples_per_frame();
        let alternating: Vec<u8> = (0..frame_samples * 3)
            .flat_map(|i| (if i % 2 == 0 { i16::MIN } else { i16::MAX }).to_le_bytes())
            .collect();
        let dc_min: Vec<u8> = (0..frame_samples * 2)
            .flat_map(|_| i16::MIN.to_le_bytes())
            .collect();
        let single_sample = i16::MAX.to_le_bytes().to_vec();
        let noise = fill_random(&mut seed, frame_samples * 2 * 2 + 6);

        for (index, pcm) in [&alternating, &dc_min, &single_sample, &noise]
            .into_iter()
            .enumerate()
        {
            let expected_frames = (pcm.len() / 2).div_ceil(frame_samples);
            let options = EncodeOptions {
                sample_rate,
                bit_rate: BitRate::try_from(if index % 2 == 0 { 5000 } else { 100_000 }).unwrap(),
                max_internal_sample_rate: if index % 2 == 0 {
                    InternalSampleRate::Hz8000
                } else {
                    InternalSampleRate::Hz24000
                },
                complexity: if index % 2 == 0 {
                    Complexity::Low
                } else {
                    Complexity::High
                },
                use_dtx: index == 1,
                use_in_band_fec: index % 2 == 1,
                packet_loss_percentage: PacketLossPercentage::try_from(if index % 2 == 1 {
                    100
                } else {
                    0
                })
                .unwrap(),
                tencent_header: index % 2 == 0,
            };
            let silk = encode_silk(pcm, options).unwrap();
            assert_eq!(stream_duration(&silk), Ok(expected_frames as u64 * 20));
            let decode_rate = match sample_rate {
                SampleRate::Hz8000 => SampleRate::Hz48000,
                SampleRate::Hz48000 => SampleRate::Hz8000,
                _ => SampleRate::Hz44100,
            };
            let decoded = decode_silk(
                &silk,
                DecodeOptions {
                    sample_rate: decode_rate,
                    loss_concealment: true,
                },
            )
            .unwrap();
            assert_eq!(
                decoded.len(),
                expected_frames * decode_rate.samples_per_frame() * 2
            );
        }
    }
}

#[test]
fn concurrent_rust_encoders_and_decoders_produce_deterministic_outputs() {
    let mut seed = 0xfeed_face_cafe_beefu64;
    let jobs: Vec<_> = ALL_RATES
        .into_iter()
        .enumerate()
        .map(|(index, sample_rate)| {
            let pcm = fill_random(&mut seed, sample_rate.samples_per_frame() * 2 * 8);
            let encode_options = EncodeOptions {
                sample_rate,
                bit_rate: BitRate::try_from(if index % 2 == 0 { 16000 } else { 64000 }).unwrap(),
                complexity: match index % 3 {
                    0 => Complexity::Low,
                    1 => Complexity::Medium,
                    _ => Complexity::High,
                },
                use_in_band_fec: index % 2 == 1,
                packet_loss_percentage: PacketLossPercentage::try_from(15).unwrap(),
                tencent_header: index % 2 == 0,
                ..EncodeOptions::default()
            };
            let decode_options = DecodeOptions {
                sample_rate,
                loss_concealment: true,
            };
            let expected_silk = encode_silk(&pcm, encode_options).unwrap();
            let expected_pcm = decode_silk(&expected_silk, decode_options).unwrap();
            (
                pcm,
                encode_options,
                decode_options,
                expected_silk,
                expected_pcm,
            )
        })
        .collect();

    let handles: Vec<_> = jobs
        .into_iter()
        .map(
            |(pcm, encode_options, decode_options, expected_silk, expected_pcm)| {
                thread::spawn(move || {
                    for _ in 0..3 {
                        let silk = encode_silk(&pcm, encode_options).unwrap();
                        assert_eq!(silk, expected_silk);
                        let decoded = decode_silk(&silk, decode_options).unwrap();
                        assert_eq!(decoded, expected_pcm);
                    }
                })
            },
        )
        .collect();

    for handle in handles {
        handle.join().unwrap();
    }
}
