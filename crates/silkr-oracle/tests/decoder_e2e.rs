#![allow(clippy::unwrap_used, clippy::panic)]

use silkr_core::{
    Container, DecodeOptions, Decoder, Error, Header, Packet, SampleRate, decode_silk,
    inspect_packet,
};
use silkr_oracle::oracle::{dec_api as sdk, decode_frame};

#[path = "decoder_e2e/fixtures.rs"]
mod fixtures;
#[path = "decoder_e2e/malformed.rs"]
mod malformed;

#[path = "support/pcm.rs"]
mod pcm;

use fixtures::{INTERNAL_RATES, StreamConfig, encode, framed};
use pcm::{OUTPUT_RATES, Signal, pcm_input};

fn assert_pcm(actual: &[i16], expected: &[i16], context: impl core::fmt::Debug) {
    assert_eq!(actual.len(), expected.len(), "{context:?}");
    if let Some(index) = actual
        .iter()
        .zip(expected)
        .position(|(left, right)| left != right)
    {
        assert_eq!(
            actual[index], expected[index],
            "{context:?}, sample {index}"
        );
    }
}

fn packet_pcm(decoder: &mut Decoder, packet: Packet<'_>) -> Result<Vec<i16>, Error> {
    let mut pcm = Vec::new();
    decoder.decode_packet(packet, |frame| pcm.extend_from_slice(frame))?;
    Ok(pcm)
}

fn compare_packet_info(packet: Packet<'_>) -> bool {
    let rust = inspect_packet(packet).unwrap();
    let native = sdk::inspect_packet(packet.payload).unwrap();
    assert_eq!(rust.sample_rate.hz(), native.rate as u32);
    assert_eq!(rust.frames().len(), native.frames);
    for (index, frame) in rust.frames().iter().enumerate() {
        assert_eq!(frame.voice_activity, native.vad[index] != 0);
        assert_eq!(frame.voiced, native.signal[index] == 0);
    }
    for delay in 1..=2 {
        let expected = sdk::redundancy(packet.payload, delay).unwrap();
        assert_eq!(rust.redundancy(delay).unwrap_or_default(), expected);
        assert_eq!(rust.redundancy(delay).is_some(), native.fec_delay == delay);
    }
    native.fec_delay != 0
}

#[test]
fn sdk_pcm_matches_across_encoder_settings_and_both_container_headers() {
    let mut saw_dtx = false;
    let mut saw_lbrr = false;
    for (rate_index, input_rate) in [
        SampleRate::Hz8000,
        SampleRate::Hz12000,
        SampleRate::Hz16000,
        SampleRate::Hz24000,
        SampleRate::Hz48000,
    ]
    .into_iter()
    .enumerate()
    {
        for (bit_index, bit_rate) in [24000, 48000, 64000].into_iter().enumerate() {
            for (flags, (dtx, fec)) in [(false, false), (true, false), (false, true), (true, true)]
                .into_iter()
                .enumerate()
            {
                let config = StreamConfig {
                    input_rate,
                    internal_rate: input_rate.hz().min(24000),
                    bit_rate,
                    complexity: ((rate_index + bit_index + flags) % 3) as i32,
                    frames_per_packet: 1 + (rate_index + 2 * bit_index + flags) % 5,
                    dtx,
                    fec,
                };
                let mut signals = vec![Signal::Tone; 8];
                signals.extend(core::iter::repeat_n(
                    Signal::Silence,
                    10_usize.div_ceil(config.frames_per_packet) + 2,
                ));
                signals.extend([Signal::Tone; 3]);
                let packets = encode(config, &signals);
                let output_rate =
                    OUTPUT_RATES[(rate_index + bit_index + flags) % OUTPUT_RATES.len()];
                let mut native = sdk::Decoder::new(output_rate.hz() as i32).unwrap();
                let mut expected = Vec::new();
                let mut fec_offsets = Vec::new();
                for (index, payload) in packets.iter().enumerate() {
                    let decoded = native.decode_packet(payload).unwrap_or_else(|code| {
                        let info = inspect_packet(Packet { offset: index, payload });
                        panic!(
                            "{config:?}, {output_rate:?}, packet {index}, length {}, SDK status {code}, Rust packet info {info:?}",
                            payload.len()
                        )
                    });
                    let frames = if payload.is_empty() {
                        assert!(dtx, "{config:?}");
                        saw_dtx = true;
                        1
                    } else {
                        assert_eq!(
                            decoded.frames_per_packet, config.frames_per_packet,
                            "{config:?}"
                        );
                        config.frames_per_packet
                    };
                    assert_eq!(decoded.pcm.len(), frames * output_rate.samples_per_frame());
                    expected.extend(decoded.pcm);
                    fec_offsets.push(decoded.in_band_fec_offset);
                }

                for header in [Header::Standard, Header::Tencent] {
                    let silk = framed(header, &packets);
                    let options = DecodeOptions {
                        sample_rate: output_rate,
                        loss_concealment: true,
                    };
                    let mut decoder = Decoder::new(options);
                    let mut actual = Vec::new();
                    for (index, packet) in Container::parse(&silk).unwrap().enumerate() {
                        let packet = packet.unwrap();
                        if !packet.payload.is_empty() && compare_packet_info(packet) {
                            assert!(fec, "{config:?}");
                            saw_lbrr = true;
                        }
                        actual.extend(packet_pcm(&mut decoder, packet).unwrap());
                        assert_eq!(
                            decoder.in_band_fec_offset(),
                            fec_offsets[index],
                            "{config:?}"
                        );
                    }
                    assert_pcm(&actual, &expected, (config, output_rate, header));
                    let expected_bytes: Vec<_> = expected
                        .iter()
                        .flat_map(|sample| sample.to_le_bytes())
                        .collect();
                    assert_eq!(decode_silk(&silk, options).unwrap(), expected_bytes);
                }
            }
        }
    }
    assert!(
        saw_dtx,
        "the reference encoder must emit zero-length DTX packets"
    );
    assert!(
        saw_lbrr,
        "the reference encoder must emit actual LBRR payloads"
    );
}

#[test]
fn native_frame_output_matches_through_loss_and_recovery_at_each_internal_rate() {
    for rate in INTERNAL_RATES {
        let mut packets = encode(
            StreamConfig {
                bit_rate: 48000,
                ..StreamConfig::new(rate, 1)
            },
            &[
                Signal::Tone,
                Signal::Tone,
                Signal::Noise,
                Signal::Limits,
                Signal::Silence,
                Signal::Tone,
            ],
        );
        packets.splice(2..2, [Vec::new(), Vec::new(), Vec::new()]);
        let mut native = decode_frame::Decoder::new().unwrap();
        let mut rust = Decoder::new(DecodeOptions {
            sample_rate: rate,
            loss_concealment: true,
        });
        for (offset, payload) in packets.iter().enumerate() {
            let expected = native.decode(payload).unwrap();
            let actual = packet_pcm(&mut rust, Packet { offset, payload }).unwrap();
            assert_eq!(actual.len(), rate.samples_per_frame());
            assert_pcm(&actual, &expected, (rate, offset));
        }
    }
}

#[test]
fn resampler_matches_sdk_across_internal_rate_switches_and_all_output_rates() {
    let mut packets = Vec::new();
    for rate in INTERNAL_RATES
        .into_iter()
        .chain(INTERNAL_RATES.into_iter().rev())
    {
        let next = encode(
            StreamConfig {
                bit_rate: 48000,
                ..StreamConfig::new(rate, 2)
            },
            &[Signal::Tone, Signal::Noise],
        );
        for payload in &next {
            assert_eq!(
                inspect_packet(Packet { offset: 0, payload })
                    .unwrap()
                    .sample_rate
                    .hz(),
                rate.hz()
            );
        }
        packets.extend(next);
        packets.push(Vec::new());
    }
    for output_rate in OUTPUT_RATES {
        let mut native = sdk::Decoder::new(output_rate.hz() as i32).unwrap();
        let mut rust = Decoder::new(DecodeOptions {
            sample_rate: output_rate,
            loss_concealment: true,
        });
        for (offset, payload) in packets.iter().enumerate() {
            let expected = native.decode_packet(payload).unwrap();
            let actual = packet_pcm(&mut rust, Packet { offset, payload }).unwrap();
            assert_pcm(&actual, &expected.pcm, (output_rate, offset));
        }
    }
}

#[test]
fn initial_loss_is_supported_at_every_output_rate_and_can_be_disabled() {
    for sample_rate in OUTPUT_RATES {
        let silk = framed(Header::Tencent, &[Vec::new()]);
        let options = DecodeOptions {
            sample_rate,
            loss_concealment: true,
        };
        assert_eq!(
            decode_silk(&silk, options).unwrap().len(),
            2 * sample_rate.samples_per_frame()
        );
        assert_eq!(
            decode_silk(
                &silk,
                DecodeOptions {
                    loss_concealment: false,
                    ..options
                }
            ),
            Err(Error::MissingPacket {
                offset: silkr_core::TENCENT_HEADER.len()
            })
        );
    }
}

#[test]
fn full_scale_pcm_and_seeded_noise_match_the_sdk_at_the_largest_packet_size() {
    let rate = SampleRate::Hz48000;
    let config = StreamConfig::new(rate, 5);
    let mut encoder = sdk::Encoder::new(config.into()).unwrap();
    let mut seed = 0x5e2a_914d;
    let mut native = sdk::Decoder::new(rate.hz() as i32).unwrap();
    let mut rust = Decoder::new(DecodeOptions {
        sample_rate: rate,
        loss_concealment: true,
    });
    for (index, signal) in [Signal::Limits, Signal::Noise, Signal::Tone, Signal::Silence]
        .into_iter()
        .enumerate()
    {
        let pcm = pcm_input(signal, rate, rate.samples_per_frame() * 5, index, &mut seed);
        let payload = encoder.encode_packet(&pcm).unwrap();
        let expected = native.decode_packet(&payload).unwrap();
        let actual = packet_pcm(
            &mut rust,
            Packet {
                offset: index,
                payload: &payload,
            },
        )
        .unwrap();
        assert_pcm(&actual, &expected.pcm, signal);
    }
}
