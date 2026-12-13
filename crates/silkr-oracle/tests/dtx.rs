use core::f64::consts::TAU;

use silkr_core::{
    DecodeOptions, EncodeOptions, Encoder, Error, Header, Writer, decode_silk, get_duration,
    inspect_packet,
};
use silkr_oracle::oracle::dec_api as sdk;

#[test]
fn suppressed_sdk_packets_need_one_concealment_call_per_input_frame() -> Result<(), Error> {
    let options = EncodeOptions {
        use_dtx: true,
        ..Default::default()
    };
    let rate = options.sample_rate;
    for frames in 1..=5 {
        let mut native = sdk::Encoder::new(sdk::EncoderOptions {
            input_rate: rate.hz() as i32,
            internal_rate: options.max_internal_sample_rate.hz() as i32,
            frames_per_packet: frames,
            bit_rate: options.bit_rate.bps() as i32,
            complexity: options.complexity as i32,
            packet_loss: 0,
            dtx: true,
            fec: false,
        })
        .expect("SDK encoder");
        let mut decoder = sdk::Decoder::new(rate.hz() as i32).expect("SDK decoder");
        let mut rust = Encoder::with_packet_frames(options, frames)?;
        let mut writer = Writer::new(Header::Standard);
        let mut reference = Vec::new();
        let mut suppressed = 0;
        let mut recovered = false;
        let packet_samples = frames * rate.samples_per_frame();
        let silence = vec![0; packet_samples];
        let voiced = (0..packet_samples)
            .map(|i| {
                let phase = TAU * 150.0 * i as f64 / f64::from(rate.hz());
                (12000.0 * phase.sin() + 5000.0 * (2.0 * phase).sin()) as i16
            })
            .collect::<Vec<_>>();
        for index in 0..25 {
            let active = !(3..22).contains(&index);
            let input = if active { &voiced } else { &silence };
            let bytes = native.encode_packet(input).expect("SDK payload");
            let packet = rust.encode_packet_with_info(input)?;
            assert_eq!(packet.payload(), bytes, "{frames} frames, packet {index}");
            writer.write_encoded_packet(&packet)?;
            let calls = if bytes.is_empty() {
                suppressed += 1;
                frames
            } else {
                recovered |= active && suppressed > 0;
                1
            };
            for _ in 0..calls {
                let output = decoder.decode_packet(&bytes).expect("SDK PCM");
                if bytes.is_empty() {
                    assert_eq!(output.pcm.len(), rate.samples_per_frame());
                }
                reference.extend(output.pcm.into_iter().flat_map(i16::to_le_bytes));
            }
        }
        assert!(recovered, "{frames} frames must exercise DTX and recovery");
        let silk = writer.finish();
        assert_eq!(reference.len(), 25 * packet_samples * 2);
        assert_eq!(
            get_duration(&silk, |packet| Ok(inspect_packet(packet)?.frames().len()))?,
            25 * frames as u64 * 20
        );
        let actual = decode_silk(&silk, DecodeOptions::default())?;
        assert_eq!(actual.len(), reference.len());
        assert_eq!(
            actual.iter().zip(reference).position(|(&a, b)| a != b),
            None
        );
    }
    Ok(())
}
