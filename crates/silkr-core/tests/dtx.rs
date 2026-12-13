use silkr_core::{
    Container, DecodeOptions, EncodeOptions, Encoder, Error, FRAME_DURATION_MS, Header, SampleRate,
    Writer, decode_silk, get_duration, inspect_packet,
};

fn assert_timeline(silk: &[u8], rate: SampleRate, samples: usize) -> Result<(), Error> {
    let duration = get_duration(silk, |packet| Ok(inspect_packet(packet)?.frames().len()))?;
    let options = DecodeOptions {
        sample_rate: rate,
        ..Default::default()
    };
    assert_eq!(
        duration,
        (samples / rate.samples_per_frame()) as u64 * FRAME_DURATION_MS
    );
    assert_eq!(decode_silk(silk, options)?.len(), 2 * samples);
    Ok(())
}

#[test]
fn silence_preserves_every_suppressed_frame_in_both_containers() -> Result<(), Error> {
    for rate in [SampleRate::Hz8000, SampleRate::Hz24000, SampleRate::Hz44100] {
        let options = EncodeOptions {
            sample_rate: rate,
            use_dtx: true,
            ..Default::default()
        };
        for frames in 1..=5 {
            let mut encoder = Encoder::with_packet_frames(options, frames)?;
            let pcm = vec![0; rate.samples_per_frame() * frames];
            let packets = (0..150 / frames)
                .map(|_| encoder.encode_packet_with_info(&pcm))
                .collect::<Result<Vec<_>, _>>()?;
            assert!(packets.iter().any(|packet| packet.payload().is_empty()));
            for header in [Header::Tencent, Header::Standard] {
                let mut writer = Writer::new(header);
                for packet in &packets {
                    assert_eq!(packet.frame_count(), frames);
                    writer.write_encoded_packet(packet)?;
                }
                let silk = writer.finish();
                let mut entries = Container::parse(&silk)?;
                assert_eq!(entries.header(), header);
                for packet in &packets {
                    let count = if packet.payload().is_empty() {
                        frames
                    } else {
                        1
                    };
                    for _ in 0..count {
                        assert_eq!(
                            entries.next().transpose()?.map(|p| p.payload),
                            Some(packet.payload())
                        );
                    }
                }
                assert_eq!(entries.next(), None);
                assert_timeline(&silk, rate, pcm.len() * packets.len())?;
            }
        }
    }
    Ok(())
}

#[test]
fn suppressed_packet_retains_its_size_across_reconfiguration_and_tail_padding() -> Result<(), Error>
{
    let options = EncodeOptions {
        use_dtx: true,
        ..Default::default()
    };
    let mut encoder = Encoder::with_packet_frames(options, 2)?;
    let frame = options.sample_rate.samples_per_frame();
    let mut writer = Writer::new(Header::Standard);
    for _ in 0..2 {
        let packet = encoder.encode_packet_with_info(&vec![0; 2 * frame])?;
        assert!(!packet.payload().is_empty());
        writer.write_encoded_packet(&packet)?;
    }

    encoder.reconfigure(options, 5)?;
    let suppressed = encoder.encode_packet_with_info(&vec![0; 5 * frame])?;
    assert!(suppressed.payload().is_empty());
    encoder.reconfigure(options, 3)?;
    let mut tail = vec![0; 2 * frame + 1];
    assert_eq!(
        encoder.encode_packet_with_info(&tail),
        Err(Error::InvalidOption("packetSampleCount"))
    );
    tail.resize(3 * frame, 0);
    let next = encoder.encode_packet_with_info(&tail)?;
    assert!(next.payload().is_empty());
    writer.write_encoded_packet(&suppressed)?;
    writer.write_encoded_packet(&next)?;
    assert_timeline(&writer.finish(), options.sample_rate, (4 + 5 + 3) * frame)
}

#[test]
fn raw_empty_entry_after_a_long_packet_still_means_one_frame() -> Result<(), Error> {
    let options = EncodeOptions::default();
    let frame = options.sample_rate.samples_per_frame();
    let mut encoder = Encoder::with_packet_frames(options, 5)?;
    let mut writer = Writer::new(Header::Tencent);
    writer.push(&encoder.encode_packet(&vec![0; 5 * frame])?)?;
    writer.push(&[])?;
    assert_timeline(&writer.finish(), options.sample_rate, 6 * frame)
}
