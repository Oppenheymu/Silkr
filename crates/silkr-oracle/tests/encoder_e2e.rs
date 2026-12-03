#![allow(clippy::unwrap_used, clippy::panic)]

use silkr_core::{
    BitRate, Complexity, Container, EncodeOptions, Encoder, Error, Header, InternalSampleRate,
    PacketLossPercentage, SampleRate, Writer, encode_silk, inspect_packet,
};
use silkr_oracle::oracle::{
    dec_api::{Encoder as SdkEncoder, EncoderOptions},
    encoder::encode_stream,
};

#[path = "encoder_e2e/capacity.rs"]
mod capacity;
#[path = "encoder_e2e/matrix.rs"]
mod matrix;
#[path = "support/pcm.rs"]
mod pcm;

use pcm::{OUTPUT_RATES, Signal, pcm_input};

fn sdk_encode(options: EncodeOptions, frames: usize, pcm: &[i16]) -> Vec<Vec<u8>> {
    let mut encoder = SdkEncoder::new(sdk_config(options, frames)).unwrap();
    let samples = options.sample_rate.samples_per_frame() * frames;
    assert!(pcm.len().is_multiple_of(samples));
    pcm.chunks_exact(samples)
        .enumerate()
        .map(|(index, input)| {
            encoder.encode_packet(input).unwrap_or_else(|status| {
                panic!("{options:?}, {frames} frames, packet {index}, SDK status {status}")
            })
        })
        .collect()
}

fn sdk_config(options: EncodeOptions, frames: usize) -> EncoderOptions {
    EncoderOptions {
        input_rate: options.sample_rate.hz() as i32,
        internal_rate: options.max_internal_sample_rate.hz() as i32,
        frames_per_packet: frames,
        bit_rate: options.bit_rate.bps() as i32,
        complexity: options.complexity as i32,
        packet_loss: i32::from(options.packet_loss_percentage.percent()),
        fec: options.use_in_band_fec,
        dtx: options.use_dtx,
    }
}

fn stream(rate: SampleRate, frames: usize, signals: &[Signal]) -> Vec<i16> {
    let mut seed = 0x1978_423d;
    signals
        .iter()
        .enumerate()
        .flat_map(|(packet, &signal)| {
            pcm_input(
                signal,
                rate,
                rate.samples_per_frame() * frames,
                packet,
                &mut seed,
            )
        })
        .collect()
}

fn rust_encode(options: EncodeOptions, frames: usize, pcm: &[i16]) -> Vec<Vec<u8>> {
    let mut rust = Encoder::with_packet_frames(options, frames).unwrap();
    let samples = options.sample_rate.samples_per_frame() * frames;
    assert!(pcm.len().is_multiple_of(samples));
    pcm.chunks_exact(samples)
        .enumerate()
        .map(|(index, input)| {
            rust.encode_packet(input).unwrap_or_else(|error| {
                panic!("{options:?}, {frames} frames, packet {index}: {error}")
            })
        })
        .collect()
}

fn compare(options: EncodeOptions, frames: usize, pcm: &[i16]) -> Vec<Vec<u8>> {
    let expected = sdk_encode(options, frames, pcm);
    let actual = rust_encode(options, frames, pcm);
    assert_packets(options, frames, &actual, &expected);
    actual
}

fn assert_packets(options: EncodeOptions, frames: usize, actual: &[Vec<u8>], expected: &[Vec<u8>]) {
    assert_eq!(actual.len(), expected.len(), "{options:?}, {frames} frames");
    for (index, (actual, expected)) in actual.iter().zip(expected).enumerate() {
        assert_eq!(
            actual, expected,
            "{options:?}, {frames} frames, packet {index}"
        );
    }
}

#[test]
fn default_encoder_matches_sdk_for_single_and_multi_frame_packets() {
    let options = EncodeOptions::default();
    let signals = [
        Signal::Silence,
        Signal::Tone,
        Signal::Tone,
        Signal::Noise,
        Signal::Limits,
        Signal::Noise,
        Signal::Silence,
        Signal::Tone,
    ];
    for frames in 1..=5 {
        compare(
            options,
            frames,
            &stream(options.sample_rate, frames, &signals),
        );
    }
}

#[test]
fn rate_and_complexity_boundaries_match_the_sdk() {
    let signals = [
        Signal::Silence,
        Signal::Tone,
        Signal::Tone,
        Signal::Noise,
        Signal::Limits,
    ];
    for rate in OUTPUT_RATES {
        for complexity in [Complexity::Low, Complexity::Medium, Complexity::High] {
            for bit_rate in [5000, 10000, 24000, 32000, 100000] {
                let options = EncodeOptions {
                    sample_rate: rate,
                    complexity,
                    bit_rate: BitRate::try_from(bit_rate).unwrap(),
                    ..EncodeOptions::default()
                };
                compare(options, 1, &stream(rate, 1, &signals));
            }
        }
    }
}

#[test]
fn reconfiguration_preserves_history_during_bandwidth_and_input_rate_changes() {
    let high = EncodeOptions {
        bit_rate: BitRate::try_from(32000).unwrap(),
        ..EncodeOptions::default()
    };
    let low = EncodeOptions {
        bit_rate: BitRate::try_from(12000).unwrap(),
        ..high
    };
    let new_input = EncodeOptions {
        sample_rate: SampleRate::Hz44100,
        max_internal_sample_rate: InternalSampleRate::Hz12000,
        complexity: Complexity::Low,
        ..high
    };
    let schedule: Vec<_> = [(high, 1, Signal::Tone); 6]
        .into_iter()
        .chain(core::iter::repeat_n((low, 1, Signal::Silence), 260))
        .chain([(high, 1, Signal::Silence), (high, 1, Signal::Tone)])
        .chain([(new_input, 3, Signal::Tone); 4])
        .chain([(high, 1, Signal::Tone); 3])
        .collect();
    let configs: Vec<_> = schedule
        .iter()
        .map(|&(options, frames, _)| sdk_config(options, frames))
        .collect();
    let mut seed = 0x1978_423d;
    let pcm: Vec<_> = schedule
        .iter()
        .enumerate()
        .flat_map(|(index, &(options, frames, signal))| {
            pcm_input(
                signal,
                options.sample_rate,
                options.sample_rate.samples_per_frame() * frames,
                index,
                &mut seed,
            )
        })
        .collect();
    let expected = encode_stream(&configs, &pcm).unwrap();
    let mut rust = Encoder::new(high);
    let mut input = pcm.as_slice();
    let mut rates = Vec::new();
    for (index, ((options, frames, _), expected)) in schedule.into_iter().zip(expected).enumerate()
    {
        rust.reconfigure(options, frames).unwrap();
        let (packet_pcm, remaining) =
            input.split_at(options.sample_rate.samples_per_frame() * frames);
        input = remaining;
        let payload = rust.encode_packet(packet_pcm).unwrap();
        assert_eq!(
            payload, expected,
            "{options:?}, {frames} frames, packet {index}"
        );
        let info = inspect_packet(silkr_core::Packet {
            offset: 0,
            payload: &payload,
        })
        .unwrap();
        assert_eq!(info.frames().len(), frames);
        rates.push(info.sample_rate);
    }
    assert_eq!(rates[0], InternalSampleRate::Hz24000);
    assert_eq!(rates[265], InternalSampleRate::Hz16000);
    assert_eq!(rates[266], InternalSampleRate::Hz24000);
    assert_eq!(rates[268], InternalSampleRate::Hz12000);
}

#[test]
fn dtx_and_redundancy_are_signaled_like_the_sdk() {
    let mut signals = vec![Signal::Tone; 12];
    signals.extend([Signal::Silence; 36]);
    signals.extend([Signal::Tone; 8]);
    for complexity in [Complexity::Low, Complexity::Medium, Complexity::High] {
        let options = EncodeOptions {
            complexity,
            use_dtx: true,
            use_in_band_fec: true,
            packet_loss_percentage: PacketLossPercentage::try_from(12).unwrap(),
            ..EncodeOptions::default()
        };
        for frames in [1, 3] {
            let packets = compare(
                options,
                frames,
                &stream(options.sample_rate, frames, &signals),
            );
            let mut writer = Writer::new(Header::Tencent);
            for packet in &packets {
                writer.push(packet).unwrap();
            }
            let silk = writer.finish();
            let packets: Vec<_> = Container::parse(&silk)
                .unwrap()
                .map(Result::unwrap)
                .collect();
            assert!(packets.iter().any(|packet| packet.payload.is_empty()));
            assert!(packets.iter().any(|packet| {
                !packet.payload.is_empty()
                    && inspect_packet(*packet).unwrap().redundancy(1).is_some()
            }));
        }
    }
}

#[test]
fn container_encoder_rejects_empty_pcm_and_incomplete_samples() {
    assert_eq!(
        encode_silk(&[], EncodeOptions::default()),
        Err(Error::EmptyPcm)
    );
    assert_eq!(
        encode_silk(&[0], EncodeOptions::default()),
        Err(Error::IncompleteSample)
    );
}

#[test]
fn encoder_state_is_send_independent_and_resettable() {
    let options = EncodeOptions {
        max_internal_sample_rate: InternalSampleRate::Hz12000,
        ..EncodeOptions::default()
    };
    let pcm = stream(options.sample_rate, 1, &[Signal::Tone, Signal::Noise]);
    let samples = options.sample_rate.samples_per_frame();
    let expected = sdk_encode(options, 1, &pcm);
    assert!(Encoder::with_packet_frames(options, 6).is_err());
    let encoder = Encoder::new(options);
    let handle = std::thread::spawn(move || {
        let mut encoder = encoder;
        assert!(encoder.reconfigure(EncodeOptions::default(), 0).is_err());
        assert_eq!(encoder.options(), options);
        assert!(encoder.encode_packet(&pcm[..samples - 1]).is_err());
        let first = encoder.encode_packet(&pcm[..samples]).unwrap();
        let second = encoder.encode_packet(&pcm[samples..]).unwrap();
        encoder.reset();
        assert_eq!(encoder.options(), options);
        assert_eq!(encoder.encode_packet(&pcm[..samples]).unwrap(), first);
        [first, second]
    });
    let mut separate = Encoder::new(options);
    let silence = vec![0; samples];
    assert_eq!(
        separate.encode_packet(&silence).unwrap(),
        sdk_encode(options, 1, &silence)[0]
    );
    assert_eq!(handle.join().unwrap().as_slice(), expected);
}
