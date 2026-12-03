use silkr_core::{BitRate, Complexity, EncodeOptions, Encoder, Error, PacketLossPercentage};
use silkr_oracle::oracle::dec_api as sdk;

use super::{Signal, compare, matrix::mixed_pcm, sdk_config, stream};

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

#[test]
fn main_payload_matches_sdk_when_redundancy_does_not_fit() {
    let options = EncodeOptions {
        bit_rate: BitRate::try_from(64000).unwrap(),
        complexity: Complexity::High,
        use_in_band_fec: true,
        packet_loss_percentage: PacketLossPercentage::try_from(20).unwrap(),
        ..EncodeOptions::default()
    };
    let frames = 5;
    let mut pcm = stream(options.sample_rate, frames, &[Signal::Noise; 6]);
    pcm.iter_mut().for_each(|sample| *sample >>= 1);
    compare(options, frames, &pcm);
}
