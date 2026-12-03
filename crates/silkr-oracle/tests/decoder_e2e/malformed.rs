use silkr_core::{
    DecodeOptions, Decoder, Error, Header, MAX_FRAMES_PER_PACKET, MAX_PACKET_BYTES, Packet,
    STANDARD_HEADER, SampleRate, TENCENT_HEADER, decode_silk, inspect_packet,
};
use silkr_oracle::oracle::entropy;

use super::{
    fixtures::{StreamConfig, encode, framed},
    packet_pcm,
    pcm::{Signal, random},
};

#[test]
fn container_errors_report_the_length_prefix_offset() {
    let packets = encode(StreamConfig::new(SampleRate::Hz24000, 1), &[Signal::Tone]);
    let complete = framed(Header::Tencent, &packets);
    let offset = TENCENT_HEADER.len();
    let length = packets[0].len();
    let options = DecodeOptions::default();
    assert_eq!(
        decode_silk(b"#!SILK_V2", options),
        Err(Error::InvalidHeader)
    );
    assert_eq!(
        decode_silk(TENCENT_HEADER, options),
        Err(Error::EmptyStream)
    );
    assert_eq!(
        decode_silk(STANDARD_HEADER, options),
        Err(Error::MissingTrailer)
    );
    assert_eq!(
        decode_silk(&complete[..offset + 1], options),
        Err(Error::TruncatedLength { offset })
    );
    assert_eq!(
        decode_silk(&complete[..complete.len() - 1], options),
        Err(Error::TruncatedPacket { offset, length })
    );
    for prefix in [MAX_PACKET_BYTES as u16 + 1, 0x8000, 0xfffe] {
        let mut bad_length = complete.clone();
        bad_length[offset..offset + 2].copy_from_slice(&prefix.to_le_bytes());
        assert_eq!(
            decode_silk(&bad_length, options),
            Err(Error::PacketTooLarge {
                offset,
                length: usize::from(prefix)
            })
        );
    }
    let mut trailing = framed(Header::Standard, &packets);
    trailing.push(0);
    assert_eq!(
        decode_silk(&trailing, options),
        Err(Error::TrailingData {
            offset: STANDARD_HEADER.len() + 2 + length
        })
    );
}

#[test]
fn truncating_a_later_frame_preserves_history_and_delivers_no_partial_pcm() {
    let packets = encode(
        StreamConfig::new(SampleRate::Hz24000, 5),
        &[Signal::Tone, Signal::Noise, Signal::Tone],
    );
    let offset = TENCENT_HEADER.len();
    let mut baseline = Decoder::new(DecodeOptions::default());
    let mut decoder = Decoder::new(DecodeOptions::default());
    let setup = Packet {
        offset,
        payload: &packets[0],
    };
    assert_eq!(
        packet_pcm(&mut decoder, setup),
        packet_pcm(&mut baseline, setup)
    );

    let mut saw_later_error = false;
    for end in 1..packets[1].len() {
        let truncated = &packets[1][..end];
        let silk = framed(Header::Tencent, &[truncated.to_vec()]);
        let error = Err(Error::CorruptPacket { offset });
        assert_eq!(decode_silk(&silk, DecodeOptions::default()), error);
        let packet = Packet {
            offset,
            payload: truncated,
        };
        assert_eq!(
            decoder.decode_packet(packet, |_| panic!("emitted a partial packet")),
            error.map(|_| ())
        );
        if !saw_later_error {
            let (parsed, status) = entropy::decode_parameters(truncated);
            saw_later_error = status != 0 && !parsed.is_empty();
        }
    }
    assert!(
        saw_later_error,
        "a truncated packet must contain a decodable first frame"
    );

    for payload in [&[][..], &packets[2]] {
        let packet = Packet { offset, payload };
        assert_eq!(
            packet_pcm(&mut decoder, packet),
            packet_pcm(&mut baseline, packet)
        );
    }
}

#[test]
fn seeded_payload_flips_and_arithmetic_boundary_bytes_never_panic() {
    let packet = encode(StreamConfig::new(SampleRate::Hz16000, 3), &[Signal::Noise]).remove(0);
    let mut seed = 0x7962_ebf3;
    let mut rejected = 0;
    for _ in 0..256 {
        let mut flipped = packet.clone();
        let position = random(&mut seed) as usize % flipped.len();
        flipped[position] ^= (random(&mut seed) >> 24) as u8 | 1;
        rejected += usize::from(check_corruption(flipped));
    }
    assert!(
        rejected > 0,
        "random byte flips must exercise decoder errors"
    );

    for length in [1, 2, 3, 4, 5, 127, 255, 511, MAX_PACKET_BYTES] {
        for byte in [0, u8::MAX] {
            check_corruption(vec![byte; length]);
        }
        for _ in 0..16 {
            let payload = (0..length)
                .map(|_| (random(&mut seed) >> 24) as u8)
                .collect();
            check_corruption(payload);
        }
    }
}

#[test]
fn removing_advertised_lbrr_bytes_returns_a_corrupt_packet_error() {
    let config = StreamConfig {
        fec: true,
        bit_rate: 48000,
        ..StreamConfig::new(SampleRate::Hz24000, 2)
    };
    let packets = encode(config, &[Signal::Tone; 8]);
    let offset = TENCENT_HEADER.len();
    let truncated = packets
        .iter()
        .find_map(|payload| {
            let info = inspect_packet(Packet { offset, payload }).unwrap();
            let redundancy = info.redundancy(1).or_else(|| info.redundancy(2))?;
            Some(payload[..payload.len() - redundancy.len()].to_vec())
        })
        .expect("the SDK encoder must emit in-band redundancy for this stream");
    let silk = framed(Header::Tencent, &[truncated]);
    assert_eq!(
        decode_silk(&silk, DecodeOptions::default()),
        Err(Error::CorruptPacket { offset })
    );
}

fn check_corruption(payload: Vec<u8>) -> bool {
    let offset = TENCENT_HEADER.len();
    let silk = framed(Header::Tencent, &[payload]);
    let options = DecodeOptions::default();
    match decode_silk(&silk, options) {
        // SILK has no checksum. Some byte changes still encode a complete packet.
        Ok(pcm) => {
            let frame_bytes = options.sample_rate.samples_per_frame() * 2;
            assert!(pcm.len().is_multiple_of(frame_bytes));
            assert!((1..=MAX_FRAMES_PER_PACKET).contains(&(pcm.len() / frame_bytes)));
            false
        }
        Err(error) => {
            assert_eq!(error, Error::CorruptPacket { offset });
            true
        }
    }
}
