#![allow(clippy::unwrap_used, clippy::panic)]

use core::f64::consts::TAU;

use silkr_core::{
    BitRate, Container, DecodeOptions, EncodeOptions, Encoder, Error, Header, PacketLossPercentage,
    STANDARD_HEADER, SampleRate, TENCENT_HEADER, Writer, decode_silk as decode,
    encode_silk as encode, inspect_packet,
};

fn get_duration(silk: &[u8]) -> Result<u64, Error> {
    silkr_core::get_duration(silk, |packet| Ok(inspect_packet(packet)?.frames().len()))
}

fn tone(rate: SampleRate, frames: usize) -> Vec<u8> {
    (0..rate.samples_per_frame() * frames)
        .flat_map(|index| {
            let t = index as f64 / f64::from(rate.hz());
            let sample = 12_000.0 * (TAU * 437.0 * t).sin();
            (sample as i16).to_le_bytes()
        })
        .collect()
}

fn noise(rate: SampleRate, frames: usize) -> Vec<u8> {
    let mut state = 1234567u32;
    (0..rate.samples_per_frame() * frames)
        .flat_map(|_| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            ((state >> 16) as i16).to_le_bytes()
        })
        .collect()
}

#[test]
fn tencent_round_trip_preserves_duration_and_decodes_audible_pcm() {
    for sample_rate in [SampleRate::Hz8000, SampleRate::Hz16000, SampleRate::Hz24000] {
        let pcm = tone(sample_rate, 30);
        let silk = encode(
            &pcm,
            EncodeOptions {
                sample_rate,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(silk.starts_with(TENCENT_HEADER));
        assert!(!silk.ends_with(&[0xff, 0xff]));
        assert_eq!(get_duration(&silk), Ok(600));

        let decoded = decode(
            &silk,
            DecodeOptions {
                sample_rate,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(decoded.len(), pcm.len());
        let peak = decoded
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&bytes| i16::from_le_bytes(bytes).unsigned_abs())
            .max();
        assert!(peak.unwrap() > 3000);
    }
}

#[test]
fn bitrate_changes_payload_size_on_active_audio() {
    let pcm = noise(SampleRate::Hz24000, 100);
    let encode_at = |rate| {
        encode(
            &pcm,
            EncodeOptions {
                bit_rate: BitRate::try_from(rate).unwrap(),
                ..Default::default()
            },
        )
        .unwrap()
    };
    let low = encode_at(24000);
    let high = encode_at(64000);
    assert!(
        high.len() > low.len() * 5 / 4,
        "{} versus {}",
        high.len(),
        low.len()
    );
    assert_eq!(get_duration(&low), get_duration(&high));
}

#[test]
fn dtx_writes_missing_frames_without_shortening_the_timeline() {
    let pcm = vec![0; SampleRate::Hz24000.samples_per_frame() * 2 * 150];
    let without_dtx = encode(&pcm, EncodeOptions::default()).unwrap();
    let with_dtx = encode(
        &pcm,
        EncodeOptions {
            use_dtx: true,
            ..Default::default()
        },
    )
    .unwrap();

    let missing = |silk: &[u8]| {
        Container::parse(silk)
            .unwrap()
            .filter(|packet| packet.as_ref().unwrap().payload.is_empty())
            .count()
    };
    assert_eq!(missing(&without_dtx), 0);
    assert!(missing(&with_dtx) > 75);
    assert!(with_dtx.len() < without_dtx.len() * 3 / 4);
    assert_eq!(get_duration(&with_dtx), Ok(3000));
    assert_eq!(
        decode(&with_dtx, DecodeOptions::default()).unwrap().len(),
        pcm.len()
    );
    assert!(matches!(
        decode(
            &with_dtx,
            DecodeOptions {
                loss_concealment: false,
                ..Default::default()
            }
        ),
        Err(Error::MissingPacket { .. })
    ));
}

#[test]
fn duration_counts_every_frame_in_real_multi_frame_packets() {
    for count in 1..=5 {
        let pcm: Vec<i16> = tone(SampleRate::Hz24000, count)
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&bytes| i16::from_le_bytes(bytes))
            .collect();
        let mut encoder = Encoder::with_packet_frames(EncodeOptions::default(), count).unwrap();
        let payload = encoder.encode_packet(&pcm).unwrap();
        let mut writer = Writer::new(Header::Standard);
        writer.push(&payload).unwrap();
        let silk = writer.finish();

        assert!(silk.starts_with(STANDARD_HEADER));
        assert!(silk.ends_with(&[0xff, 0xff]));
        assert_eq!(Container::parse(&silk).unwrap().count(), 1);
        assert_eq!(get_duration(&silk), Ok(count as u64 * 20));
        assert_eq!(
            decode(&silk, DecodeOptions::default()).unwrap().len(),
            pcm.len() * 2
        );
    }
}

#[test]
fn handles_resampling_with_active_forward_error_correction() {
    let decode_options = DecodeOptions {
        sample_rate: SampleRate::Hz44100,
        ..Default::default()
    };
    for sample_rate in [
        SampleRate::Hz12000,
        SampleRate::Hz32000,
        SampleRate::Hz44100,
        SampleRate::Hz48000,
    ] {
        let pcm = tone(sample_rate, 50);
        let silk = encode(
            &pcm,
            EncodeOptions {
                sample_rate,
                bit_rate: BitRate::try_from(32000).unwrap(),
                packet_loss_percentage: PacketLossPercentage::try_from(20).unwrap(),
                use_in_band_fec: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(get_duration(&silk), Ok(1000));
        assert_eq!(decode(&silk, decode_options).unwrap().len(), 44100 * 2);
    }
}

#[test]
fn invalid_pcm_and_silk_return_structured_errors() {
    let options = EncodeOptions::default();
    assert_eq!(encode(&[], options), Err(Error::EmptyPcm));
    assert_eq!(encode(&[0, 0, 0], options), Err(Error::IncompleteSample));
    let short = encode(&[0, 0], options).unwrap();
    assert_eq!(get_duration(&short), Ok(20));

    let silk = encode(&tone(SampleRate::Hz24000, 4), options).unwrap();
    let offset = TENCENT_HEADER.len();
    let mut bad_header = silk.clone();
    bad_header[0] = b'x';
    let mut corrupt = silk.clone();
    let packet = Container::parse(&silk).unwrap().next().unwrap().unwrap();
    corrupt[offset + 2..offset + 2 + packet.payload.len()].fill(0);
    let cases = [
        (bad_header.as_slice(), Error::InvalidHeader),
        (&silk[..offset], Error::EmptyStream),
        (&silk[..offset + 1], Error::TruncatedLength { offset }),
        (
            &silk[..offset + 3],
            Error::TruncatedPacket {
                offset,
                length: packet.payload.len(),
            },
        ),
        (&corrupt[..], Error::CorruptPacket { offset }),
    ];
    for (input, error) in cases {
        assert_eq!(decode(input, DecodeOptions::default()), Err(error));
        assert_eq!(get_duration(input), Err(error));
    }
}

#[test]
fn pads_a_partial_tail_and_validates_standard_and_tencent_trailers() {
    let mut pcm = tone(SampleRate::Hz24000, 2);
    pcm.truncate(pcm.len() - 2);
    let silk = encode(
        &pcm,
        EncodeOptions {
            tencent_header: false,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(get_duration(&silk), Ok(40));
    assert_eq!(
        get_duration(&silk[..silk.len() - 2]),
        Err(Error::MissingTrailer)
    );
    let mut tencent = vec![2];
    tencent.extend_from_slice(&silk);
    assert_eq!(get_duration(&tencent), Ok(40));
    tencent.push(0);
    assert_eq!(
        get_duration(&tencent),
        Err(Error::TrailingData {
            offset: tencent.len() - 3
        })
    );
}
