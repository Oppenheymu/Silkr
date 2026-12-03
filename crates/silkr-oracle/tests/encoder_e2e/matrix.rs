use silkr_core::{
    BitRate, Complexity, Container, DecodeOptions, EncodeOptions, FRAME_DURATION_MS, Header,
    PacketLossPercentage, STANDARD_HEADER, SampleRate, TENCENT_HEADER, Writer, decode_silk,
    encode_silk, get_duration, inspect_packet,
};
use silkr_oracle::oracle::dec_api as sdk;

use super::{Signal, assert_packets, compare, rust_encode, sdk_encode, stream};

const INPUT_RATES: [SampleRate; 6] = [
    SampleRate::Hz8000,
    SampleRate::Hz12000,
    SampleRate::Hz16000,
    SampleRate::Hz24000,
    SampleRate::Hz44100,
    SampleRate::Hz48000,
];
const HEADERS: [Header; 2] = [Header::Standard, Header::Tencent];

#[test]
fn matrix_at_20_ms() {
    compare_matrix(1);
}

#[test]
fn matrix_at_40_ms() {
    compare_matrix(2);
}

#[test]
fn matrix_at_60_ms() {
    compare_matrix(3);
}

#[test]
fn matrix_at_100_ms() {
    compare_matrix(5);
}

fn compare_matrix(frames: usize) {
    let mut saw_dtx = false;
    let mut saw_lbrr = false;
    for rate in INPUT_RATES {
        let pcm = mixed_pcm(rate, frames, 3);
        for bps in [12000, 24000, 48000, 64000] {
            for complexity in [Complexity::Low, Complexity::Medium, Complexity::High] {
                for (dtx, fec) in [(false, false), (false, true), (true, false), (true, true)] {
                    let options = EncodeOptions {
                        sample_rate: rate,
                        bit_rate: BitRate::try_from(bps).unwrap(),
                        complexity,
                        use_dtx: dtx,
                        use_in_band_fec: fec,
                        packet_loss_percentage: if fec {
                            PacketLossPercentage::try_from(20).unwrap()
                        } else {
                            PacketLossPercentage::default()
                        },
                        ..EncodeOptions::default()
                    };
                    let expected = sdk_encode(options, frames, &pcm);
                    let actual = rust_encode(options, frames, &pcm);
                    assert_packets(options, frames, &actual, &expected);
                    for (index, payload) in expected.iter().enumerate() {
                        if payload.is_empty() {
                            assert!(dtx, "{options:?}, packet {index}");
                            saw_dtx = true;
                        } else {
                            let info = sdk::inspect_packet(payload).unwrap_or_else(|code| {
                                panic!("{options:?}, packet {index}, SDK status {code}")
                            });
                            assert_eq!(info.frames, frames, "{options:?}, packet {index}");
                            if info.fec_delay != 0 {
                                assert!(fec, "{options:?}, packet {index}");
                                if !saw_lbrr {
                                    saw_lbrr = !sdk::redundancy(payload, info.fec_delay)
                                        .unwrap()
                                        .is_empty();
                                }
                            }
                        }
                    }
                    for header in HEADERS {
                        let mut writer = Writer::new(header);
                        for payload in &actual {
                            writer.push(payload).unwrap();
                        }
                        assert_stream_bytes(
                            &writer.finish(),
                            &sdk_container(header, &expected),
                            (options, frames, header),
                        );
                    }
                }
            }
        }
    }
    assert!(saw_dtx, "{frames} frames must exercise DTX suppression");
    assert!(
        saw_lbrr,
        "{frames} frames must carry an actual LBRR payload"
    );
}

pub(super) fn mixed_pcm(rate: SampleRate, frames: usize, noise_shift: u32) -> Vec<i16> {
    let packet_samples = rate.samples_per_frame() * frames;
    let mut pcm = vec![0; packet_samples];
    pcm.extend((0..packet_samples).map(|index| {
        let time = index as f64 / f64::from(rate.hz());
        (18000.0 * (core::f64::consts::TAU * 223.0 * time).sin()) as i16
    }));
    pcm.extend((0..3 * packet_samples).map(|index| voiced_pcm(index, rate)));
    pcm.extend(
        stream(rate, frames, &[Signal::Noise])
            .into_iter()
            .map(|sample| sample >> noise_shift),
    );
    pcm.extend((0..packet_samples).map(|index| {
        if index < packet_samples / 2 {
            i16::MIN
        } else {
            i16::MAX
        }
    }));
    pcm.resize(pcm.len() + 24_usize.div_ceil(frames) * packet_samples, 0);
    pcm.extend(stream(rate, frames, &[Signal::Tone, Signal::Tone]));
    pcm
}

fn voiced_pcm(index: usize, rate: SampleRate) -> i16 {
    use core::f64::consts::TAU;

    let time = index as f64 / f64::from(rate.hz());
    let phase = TAU * 150.0 * time + 1.5 * (TAU * 4.0 * time).sin();
    let envelope = 0.6 + 0.4 * (TAU * 9.0 * time).sin();
    let vowel = 11_000.0 * phase.sin()
        + 5_000.0 * (2.0 * phase).sin()
        + 2_500.0 * (4.0 * phase).sin()
        + 1_000.0 * (7.0 * phase).sin();
    (vowel * envelope) as i16
}

#[test]
fn continuous_streams_over_five_seconds_match_at_every_input_rate_and_packet_size() {
    for rate in INPUT_RATES {
        for frames in [1, 2, 3, 5] {
            let frame_count = 5_000 / FRAME_DURATION_MS as usize;
            let signals: Vec<_> = [Signal::Tone, Signal::Tone, Signal::Noise, Signal::Silence]
                .into_iter()
                .cycle()
                .take(frame_count / frames + 1)
                .collect();
            let pcm = stream(rate, frames, &signals);
            assert!(pcm.len() > 5 * rate.hz() as usize);
            let options = EncodeOptions {
                sample_rate: rate,
                ..EncodeOptions::default()
            };
            compare(options, frames, &pcm);
        }
    }
}

#[test]
fn container_round_trip_matches_sdk_pcm_and_duration_at_every_input_rate() {
    for rate in INPUT_RATES {
        let frame_samples = rate.samples_per_frame();
        let short = stream(rate, 1, &[Signal::Noise]);
        let pcm = mixed_pcm(rate, 1, 3);
        let tail = pcm.len() - frame_samples / 2 + 17;
        for input in [&short[..1], &short, &pcm[..tail]] {
            let samples = input.len();
            let bytes = pcm_bytes(input);
            let mut padded = input.to_vec();
            padded.resize(samples.next_multiple_of(frame_samples), 0);
            for dtx in [false, true] {
                let options = EncodeOptions {
                    sample_rate: rate,
                    use_dtx: dtx,
                    use_in_band_fec: true,
                    packet_loss_percentage: PacketLossPercentage::try_from(20).unwrap(),
                    ..EncodeOptions::default()
                };
                let packets = sdk_encode(options, 1, &padded);
                let expected_pcm = sdk_decode(rate, &packets);
                assert_eq!(expected_pcm.len(), padded.len(), "{options:?}, {samples}");
                let duration = (expected_pcm.len() / frame_samples) as u64 * FRAME_DURATION_MS;
                let expected_bytes = pcm_bytes(&expected_pcm);
                for header in HEADERS {
                    let context = (options, header, samples);
                    let silk = encode_silk(&bytes, with_header(options, header)).unwrap();
                    assert_stream_bytes(&silk, &sdk_container(header, &packets), context);
                    assert_eq!(Container::parse(&silk).unwrap().header(), header);
                    let decoded = decode_silk(
                        &silk,
                        DecodeOptions {
                            sample_rate: rate,
                            ..DecodeOptions::default()
                        },
                    )
                    .unwrap_or_else(|error| panic!("{context:?}: {error}"));
                    assert_stream_bytes(&decoded, &expected_bytes, context);
                    assert_eq!(
                        get_duration(&silk, |packet| Ok(inspect_packet(packet)?.frames().len()))
                            .unwrap(),
                        duration,
                        "{context:?}"
                    );
                }
            }
        }
    }
}

fn with_header(options: EncodeOptions, header: Header) -> EncodeOptions {
    EncodeOptions {
        tencent_header: header == Header::Tencent,
        ..options
    }
}

fn sdk_container(header: Header, packets: &[Vec<u8>]) -> Vec<u8> {
    let mut output = match header {
        Header::Standard => STANDARD_HEADER.to_vec(),
        Header::Tencent => TENCENT_HEADER.to_vec(),
    };
    for payload in packets {
        output.extend(u16::try_from(payload.len()).unwrap().to_le_bytes());
        output.extend(payload);
    }
    if header == Header::Standard {
        output.extend(u16::MAX.to_le_bytes());
    }
    output
}

fn sdk_decode(rate: SampleRate, packets: &[Vec<u8>]) -> Vec<i16> {
    let mut decoder = sdk::Decoder::new(rate.hz() as i32).unwrap();
    packets
        .iter()
        .enumerate()
        .flat_map(|(index, payload)| {
            decoder
                .decode_packet(payload)
                .unwrap_or_else(|code| panic!("{rate:?}, packet {index}, SDK status {code}"))
                .pcm
        })
        .collect()
}

fn pcm_bytes(pcm: &[i16]) -> Vec<u8> {
    pcm.iter().flat_map(|sample| sample.to_le_bytes()).collect()
}

fn assert_stream_bytes(actual: &[u8], expected: &[u8], context: impl core::fmt::Debug) {
    assert_eq!(actual.len(), expected.len(), "{context:?}");
    if let Some(index) = actual.iter().zip(expected).position(|(a, b)| a != b) {
        assert_eq!(actual[index], expected[index], "{context:?}, byte {index}");
    }
}
