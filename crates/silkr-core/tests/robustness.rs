#![allow(clippy::unwrap_used, clippy::panic)]

use silkr_core::{
    DecodeOptions, Decoder, Error, Header, MAX_FRAMES_PER_PACKET, MAX_PACKET_BYTES, Packet,
    STANDARD_HEADER, SampleRate, TENCENT_HEADER, Writer, decode_silk, encode_silk, get_duration,
    inspect_packet,
};

#[path = "robustness/boundaries.rs"]
mod boundaries;
#[path = "robustness/randomized.rs"]
mod randomized;

pub(crate) const ALL_RATES: [SampleRate; 7] = [
    SampleRate::Hz8000,
    SampleRate::Hz12000,
    SampleRate::Hz16000,
    SampleRate::Hz24000,
    SampleRate::Hz32000,
    SampleRate::Hz44100,
    SampleRate::Hz48000,
];

pub(crate) fn next_u32(state: &mut u64) -> u32 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    (*state >> 32) as u32
}

pub(crate) fn fill_random(state: &mut u64, len: usize) -> Vec<u8> {
    (0..len).map(|_| (next_u32(state) >> 24) as u8).collect()
}

pub(crate) fn stream_duration(silk: &[u8]) -> Result<u64, Error> {
    get_duration(silk, |packet| Ok(inspect_packet(packet)?.frames().len()))
}

fn assert_structured_decode_result(silk: &[u8], options: DecodeOptions) -> bool {
    let frame_bytes = options.sample_rate.samples_per_frame() * 2;
    match decode_silk(silk, options) {
        Ok(pcm) => {
            assert!(!pcm.is_empty());
            assert!(pcm.len().is_multiple_of(frame_bytes));
            let duration = stream_duration(silk).expect("decodable stream must have a duration");
            assert_eq!(duration, (pcm.len() / frame_bytes) as u64 * 20);
            false
        }
        Err(error) => {
            assert!(
                !matches!(error, Error::Codec { .. } | Error::InvalidOption(_)),
                "unexpected error variant for malformed stream: {error:?}"
            );
            true
        }
    }
}

#[test]
fn arbitrary_fuzz_streams_and_corrupted_containers_return_structured_errors() {
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let options = DecodeOptions::default();

    // Arbitrary raw byte slices and near-miss headers.
    let mut raw_cases: Vec<Vec<u8>> = vec![
        Vec::new(),
        b"#!SILK_V".to_vec(),
        b"\x02#!SILK_V".to_vec(),
        b"\x03#!SILK_V3".to_vec(),
        [STANDARD_HEADER, &[0xff, 0xff]].concat(),
        [TENCENT_HEADER, &[0xff, 0xff]].concat(),
        [TENCENT_HEADER, &[0xff, 0xff, 0x00]].concat(),
    ];
    for len in [1, 2, 8, 9, 10, 11, 16, 64, 512, 1500] {
        raw_cases.push(fill_random(&mut seed, len));
    }
    for bytes in &raw_cases {
        assert!(assert_structured_decode_result(bytes, options));
        assert!(stream_duration(bytes).is_err());
    }

    // Valid headers followed by fuzzed packet streams (length boundaries and random payloads).
    let mut rejected = 0usize;
    for header in [TENCENT_HEADER, STANDARD_HEADER] {
        for len in [0, 1, 2, 3, 7, 32, 128, 512, 1026, 2048] {
            for _ in 0..8 {
                let mut stream = Vec::with_capacity(header.len() + len);
                stream.extend_from_slice(header);
                stream.extend_from_slice(&fill_random(&mut seed, len));
                rejected += usize::from(assert_structured_decode_result(&stream, options));
                let _ = stream_duration(&stream);
            }
        }
        for prefix in [0u16, 1, 2, 17, 1024, 1025, 0x8000, 0xfffe, 0xffff] {
            for tail_len in [0, 1, 4, 64, 1024] {
                let mut stream = header.to_vec();
                stream.extend_from_slice(&prefix.to_le_bytes());
                stream.extend_from_slice(&fill_random(&mut seed, tail_len));
                rejected += usize::from(assert_structured_decode_result(&stream, options));
                let _ = stream_duration(&stream);
            }
        }
    }

    // Random multi-byte mutations across a valid multi-packet stream.
    let pcm = fill_random(&mut seed, SampleRate::Hz24000.samples_per_frame() * 2 * 6);
    let valid = encode_silk(&pcm, Default::default()).unwrap();
    for _ in 0..128 {
        let mut mutated = valid.clone();
        let edits = 1 + (next_u32(&mut seed) as usize % 4);
        for _ in 0..edits {
            let pos = TENCENT_HEADER.len()
                + (next_u32(&mut seed) as usize % (mutated.len() - TENCENT_HEADER.len()));
            mutated[pos] ^= (next_u32(&mut seed) >> 24) as u8 | 1;
        }
        rejected += usize::from(assert_structured_decode_result(&mutated, options));
        let _ = stream_duration(&mutated);
    }
    assert!(rejected > 100);
}

#[test]
fn oversized_and_zero_length_packets_enforce_limits_and_preserve_timeline() {
    let mut writer = Writer::new(Header::Tencent);
    let oversized = vec![0x5au8; MAX_PACKET_BYTES + 1];
    assert_eq!(
        writer.push(&oversized),
        Err(Error::PacketTooLarge {
            offset: TENCENT_HEADER.len(),
            length: MAX_PACKET_BYTES + 1,
        })
    );

    let big_packet = Packet {
        offset: 42,
        payload: &oversized,
    };
    assert_eq!(
        inspect_packet(big_packet),
        Err(Error::PacketTooLarge {
            offset: 42,
            length: MAX_PACKET_BYTES + 1,
        })
    );
    let mut decoder = Decoder::new(DecodeOptions::default());
    assert_eq!(
        decoder.decode_packet(big_packet, |_| panic!("must not emit PCM")),
        Err(Error::PacketTooLarge {
            offset: 42,
            length: MAX_PACKET_BYTES + 1,
        })
    );

    // Exact MAX_PACKET_BYTES boundary payloads never panic.
    let mut seed = 0x51a7_c0deu64;
    for payload in [
        vec![0u8; MAX_PACKET_BYTES],
        vec![u8::MAX; MAX_PACKET_BYTES],
        fill_random(&mut seed, MAX_PACKET_BYTES),
    ] {
        let packet = Packet {
            offset: 10,
            payload: &payload,
        };
        if let Err(err) = inspect_packet(packet) {
            assert_eq!(err, Error::CorruptPacket { offset: 10 });
        }
        let mut frames = 0usize;
        match decoder.decode_packet(packet, |_| frames += 1) {
            Ok(()) => assert!((1..=MAX_FRAMES_PER_PACKET).contains(&frames)),
            Err(err) => assert_eq!(err, Error::CorruptPacket { offset: 10 }),
        }
    }

    // Empty payload inspection and long bursts of zero-length packets.
    assert_eq!(
        inspect_packet(Packet {
            offset: 12,
            payload: &[],
        }),
        Err(Error::MissingPacket { offset: 12 })
    );
    for header in [Header::Tencent, Header::Standard] {
        let mut empty_stream = Writer::new(header);
        assert_eq!(
            decode_silk(&empty_stream.finish(), DecodeOptions::default()),
            Err(Error::EmptyStream)
        );
        empty_stream = Writer::new(header);
        for _ in 0..64 {
            empty_stream.push(&[]).unwrap();
        }
        let burst = empty_stream.finish();
        assert_eq!(stream_duration(&burst), Ok(64 * 20));
        for rate in [SampleRate::Hz8000, SampleRate::Hz48000] {
            let decoded = decode_silk(
                &burst,
                DecodeOptions {
                    sample_rate: rate,
                    loss_concealment: true,
                },
            )
            .unwrap();
            assert_eq!(decoded.len(), 64 * rate.samples_per_frame() * 2);
            assert!(matches!(
                decode_silk(
                    &burst,
                    DecodeOptions {
                        sample_rate: rate,
                        loss_concealment: false,
                    }
                ),
                Err(Error::MissingPacket { .. })
            ));
        }
    }
}
