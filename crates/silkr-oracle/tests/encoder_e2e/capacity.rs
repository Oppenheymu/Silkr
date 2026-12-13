use silkr_core::{
    BitRate, Complexity, Decoder, EncodeOptions, Encoder, Error, Header, MAX_PACKET_BYTES, Packet,
    PacketLossPercentage, SampleRate, Writer, decode_silk, get_duration, inspect_packet,
};
use silkr_oracle::oracle::dec_api as sdk;

use super::{Signal, matrix::mixed_pcm, pcm_input, sdk_config, stream};

#[test]
fn full_scale_noise_reports_the_sdk_range_coder_limit() {
    let options = EncodeOptions {
        bit_rate: BitRate::try_from(64000).unwrap(),
        complexity: Complexity::Low,
        ..EncodeOptions::default()
    };
    let frames = 5;
    let pcm = mixed_pcm(options.sample_rate, frames, 0);
    let packet_samples = options.sample_rate.samples_per_frame() * frames;
    let mut native = sdk::Encoder::new(sdk_config(options, frames)).unwrap();
    let mut rust = Encoder::with_packet_frames(options, frames).unwrap();
    for (index, packet) in pcm.chunks_exact(packet_samples).enumerate() {
        match native.encode_packet(packet) {
            Ok(expected) => {
                assert_eq!(
                    rust.encode_packet(packet).unwrap(),
                    expected,
                    "packet {index}"
                );
            }
            Err(status) => {
                assert_eq!((index, status), (5, -9));
                assert_eq!(
                    rust.encode_packet(packet),
                    Err(Error::Codec {
                        operation: "encode packet",
                        status,
                    }),
                    "packet {index}",
                );
                return;
            }
        }
    }
    panic!("the full-scale input must reach the SDK's arithmetic coder limit");
}

const FRAMES: usize = 5;

fn fec_noise(packets: usize) -> (EncodeOptions, Vec<i16>) {
    let options = EncodeOptions {
        sample_rate: SampleRate::Hz24000,
        bit_rate: BitRate::try_from(64000).unwrap(),
        complexity: Complexity::High,
        use_in_band_fec: true,
        packet_loss_percentage: PacketLossPercentage::try_from(20).unwrap(),
        ..EncodeOptions::default()
    };
    let mut pcm = stream(options.sample_rate, FRAMES, &vec![Signal::Noise; packets]);
    pcm.iter_mut().for_each(|sample| *sample >>= 1);
    (options, pcm)
}

fn check_missing_suffix(original: &[u8], offset: usize) {
    let packet = Packet {
        offset,
        payload: original,
    };
    let error = Error::CorruptPacket { offset };
    assert_eq!(inspect_packet(packet), Err(error));
    assert_eq!(
        Decoder::new(Default::default()).decode_packet(packet, |_| {}),
        Err(error)
    );
    assert!(sdk::inspect_packet(original).is_err());
    let (partial, status) = silkr_oracle::oracle::entropy::decode_parameters(original);
    assert_eq!((partial.len(), status), (FRAMES - 1, -5));

    // One diagnostic byte exposes the symbol rejected by the SDK's final length check.
    // Never pass this probe to the stream decoder as a valid packet.
    let mut probe = original.to_vec();
    probe.push(0);
    let (frames, status) = silkr_oracle::oracle::entropy::decode_parameters(&probe);
    assert_eq!((frames.len(), status), (FRAMES, 0));
    let last = frames.last().unwrap();
    assert_eq!((last.termination, last.bytes_left), (2, 1));
}

fn check_stream(pcm: &[i16], packets: &[Vec<u8>]) {
    let rate = SampleRate::Hz24000;
    let mut rust = Decoder::new(Default::default());
    let mut native = sdk::Decoder::new(rate.hz() as i32).unwrap();
    let mut writer = Writer::new(Header::Tencent);
    let mut samples = Vec::new();
    for (offset, payload) in packets.iter().enumerate() {
        let packet = Packet { offset, payload };
        assert_eq!(inspect_packet(packet).unwrap().frames().len(), FRAMES);
        let start = samples.len();
        rust.decode_packet(packet, |frame| samples.extend_from_slice(frame))
            .unwrap();
        assert_eq!(samples.len() - start, FRAMES * rate.samples_per_frame());
        assert_eq!(
            &samples[start..],
            native.decode_packet(payload).unwrap().pcm
        );
        writer.push(payload).unwrap();
    }
    assert_eq!(samples.len(), pcm.len());
    let silk = writer.finish();
    let duration =
        get_duration(&silk, |packet| Ok(inspect_packet(packet)?.frames().len())).unwrap();
    assert_eq!(duration * u64::from(rate.hz()), pcm.len() as u64 * 1000);
    let expected = samples
        .into_iter()
        .flat_map(i16::to_le_bytes)
        .collect::<Vec<_>>();
    assert_eq!(decode_silk(&silk, Default::default()).unwrap(), expected);
}

#[test]
fn overflowing_lbrr_changes_only_the_final_arithmetic_code() {
    let (options, pcm) = fec_noise(6);
    let sdk = super::sdk_encode(options, FRAMES, &pcm);
    let rust = super::rust_encode(options, FRAMES, &pcm);
    // Pin both final codes. Compare every other byte directly against the unmodified SDK.
    let tails = [
        ([61, 167], [61, 95]),
        ([246, 215], [246, 201]),
        ([66, 171], [66, 155]),
        ([129, 143], [128, 223]),
        ([64, 27], [64, 11]),
    ];
    assert_eq!(
        sdk.iter().map(Vec::len).collect::<Vec<_>>(),
        [564, 517, 535, 510, 577, 552]
    );
    assert_eq!(sdk.len(), rust.len());
    assert_eq!(rust[0], sdk[0]);
    for (i, (old, new)) in tails.into_iter().enumerate() {
        let index = i + 1;
        let original = &sdk[index];
        check_missing_suffix(original, index);
        let (prefix, tail) = original.split_at(original.len() - old.len());
        assert_eq!(tail, old);
        assert_eq!(rust[index], [prefix, &new].concat());
        assert_eq!(sdk::inspect_packet(&rust[index]).unwrap().fec_delay, 0);
    }
    check_stream(&pcm, &rust);
}

#[test]
fn lbrr_is_kept_through_exact_capacity_and_dropped_one_byte_beyond() {
    let (options, noise) = fec_noise(2);
    let mut suffix = Vec::new();
    for (scale, total) in [(533, 1023), (486, 1024), (484, 1025)] {
        let mut pcm = noise.clone();
        for sample in &mut pcm[noise.len() / 2..] {
            *sample = (i32::from(*sample) * scale / 1000) as i16;
        }
        // The next low-entropy packet must resume exact SDK parity, including
        // the redundancy generated while the previous packet was assembled.
        pcm.resize(noise.len() * 3 / 2, 0);
        let sdk = super::sdk_encode(options, FRAMES, &pcm);
        let rust = super::rust_encode(options, FRAMES, &pcm);
        assert_eq!(rust[0], sdk[0]);
        assert_eq!(rust[2], sdk[2]);
        assert!(!sdk::redundancy(&rust[2], 1).unwrap().is_empty());
        let info = inspect_packet(Packet {
            offset: 1,
            payload: &rust[1],
        })
        .unwrap();
        if total <= MAX_PACKET_BYTES {
            assert_eq!(rust, sdk);
            assert_eq!(rust[1].len(), total);
            let lbrr = sdk::redundancy(&sdk[1], 1).unwrap();
            assert_eq!(lbrr.len(), 564);
            assert_eq!(info.redundancy(1), Some(lbrr.as_slice()));
            if !suffix.is_empty() {
                assert_eq!(suffix, lbrr);
            }
            suffix = lbrr;
        } else {
            assert_eq!(sdk[1].len() + suffix.len(), total);
            check_missing_suffix(&sdk[1], 1);
            assert_eq!(info.redundancy(1), None);
            assert_eq!(info.redundancy(2), None);
        }
        check_stream(&pcm, &rust);
    }
}

#[test]
fn shorter_terminator_cannot_hide_an_oversized_main_payload() {
    let rate = SampleRate::Hz24000;
    let options = EncodeOptions {
        sample_rate: rate,
        bit_rate: BitRate::try_from(100000).unwrap(),
        complexity: Complexity::Low,
        use_in_band_fec: true,
        packet_loss_percentage: PacketLossPercentage::try_from(2).unwrap(),
        ..Default::default()
    };
    let samples = rate.samples_per_frame() * FRAMES;
    let mut seed = 0x1978_423d;
    let tone = pcm_input(Signal::Tone, rate, samples, 0, &mut seed);
    seed += 2;
    let mut noise = pcm_input(Signal::Noise, rate, samples, 1, &mut seed);
    for sample in &mut noise {
        *sample = (i32::from(*sample) * 3640 / 10000) as i16;
    }
    let mut native = sdk::Encoder::new(sdk_config(options, FRAMES)).unwrap();
    let mut rust = Encoder::with_packet_frames(options, FRAMES).unwrap();
    for _ in 0..2 {
        assert_eq!(
            rust.encode_packet(&tone).unwrap(),
            native.encode_packet(&tone).unwrap()
        );
    }
    // Replacing the LBRR symbol prematurely used to turn this into a 1024-byte success.
    assert_eq!(native.encode_packet(&noise), Err(-4));
    assert_eq!(
        rust.encode_packet(&noise),
        Err(Error::Codec {
            operation: "encode packet",
            status: -4,
        })
    );
    let mut fresh = Encoder::with_packet_frames(options, FRAMES).unwrap();
    assert_eq!(
        rust.encode_packet(&tone).unwrap(),
        fresh.encode_packet(&tone).unwrap()
    );
}

#[test]
fn maximum_rate_noise_reaches_the_sdk_range_limit_without_fec() {
    let rate = SampleRate::Hz24000;
    let frames = 5;
    let pcm = mixed_pcm(rate, frames, 3);
    for use_dtx in [false, true] {
        let options = EncodeOptions {
            sample_rate: rate,
            bit_rate: BitRate::try_from(100000).unwrap(),
            complexity: Complexity::Low,
            use_dtx,
            ..Default::default()
        };
        let mut encoder = Encoder::with_packet_frames(options, frames).unwrap();
        let mut native = sdk::Encoder::new(sdk_config(options, frames)).unwrap();
        let mut packets = pcm.chunks_exact(rate.samples_per_frame() * frames);
        for _ in 0..5 {
            let input = packets.next().unwrap();
            assert_eq!(
                encoder.encode_packet(input).unwrap(),
                native.encode_packet(input).unwrap()
            );
        }
        let noise = packets.next().unwrap();
        assert_eq!(native.encode_packet(noise), Err(-9));
        assert_eq!(
            encoder.encode_packet(noise),
            Err(Error::Codec {
                operation: "encode packet",
                status: -9
            })
        );
    }
}
