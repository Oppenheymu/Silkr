use silkr_core::{
    DecodeOptions, EncodeOptions, Encoder, Error, Header, Limits, SampleRate, Writer, decode_silk,
    decode_silk_controlled, decode_silk_with_limits, duration_ms, encode_silk,
    encode_silk_controlled, encode_silk_with_limits,
};

fn exact(input: &[u8], output: &[u8], duration: u64) -> Limits {
    Limits {
        max_input_bytes: Some(input.len() as u64),
        max_output_bytes: Some(output.len() as u64),
        max_duration_ms: Some(duration),
    }
}

fn below(exact: Limits) -> [(Limits, Error); 3] {
    [
        (
            Limits {
                max_input_bytes: exact.max_input_bytes.map(|n| n - 1),
                ..exact
            },
            Error::LimitExceeded("maxInputBytes"),
        ),
        (
            Limits {
                max_output_bytes: exact.max_output_bytes.map(|n| n - 1),
                ..exact
            },
            Error::LimitExceeded("maxOutputBytes"),
        ),
        (
            Limits {
                max_duration_ms: exact.max_duration_ms.map(|n| n - 1),
                ..exact
            },
            Error::LimitExceeded("maxDurationMs"),
        ),
    ]
}

#[test]
fn padded_pcm_and_framing_have_inclusive_limits() -> Result<(), Error> {
    for tencent_header in [true, false] {
        let options = EncodeOptions {
            tencent_header,
            ..Default::default()
        };
        let pcm = vec![42; 962];
        let silk = encode_silk(&pcm, options)?;
        assert_eq!(duration_ms(&silk)?, 40);
        let limits = exact(&pcm, &silk, 40);
        assert_eq!(encode_silk_with_limits(&pcm, options, limits)?, silk);
        for (limits, error) in below(limits) {
            assert_eq!(encode_silk_with_limits(&pcm, options, limits), Err(error));
        }
    }
    Ok(())
}

#[test]
fn multi_frame_and_concealed_pcm_count_at_every_output_rate() -> Result<(), Error> {
    let mut writer = Writer::new(Header::Standard);
    let mut encoder = Encoder::with_packet_frames(EncodeOptions::default(), 5)?;
    writer.write_encoded_packet(&encoder.encode_packet_with_info(&[123; 2400])?)?;
    for _ in 0..20 {
        writer.push(&[])?;
    }
    let silk = writer.finish();
    assert_eq!(duration_ms(&silk)?, 500);
    for rate in [8000, 12000, 16000, 24000, 32000, 44100, 48000] {
        let options = DecodeOptions {
            sample_rate: SampleRate::try_from(rate)?,
            ..Default::default()
        };
        let pcm = decode_silk(&silk, options)?;
        assert_eq!(pcm.len(), rate as usize);
        let limits = exact(&silk, &pcm, 500);
        assert_eq!(decode_silk_with_limits(&silk, options, limits)?, pcm);
        for (limits, error) in below(limits) {
            assert_eq!(decode_silk_with_limits(&silk, options, limits), Err(error));
        }
        let mut checks = 0;
        let result = decode_silk_controlled(
            &silk,
            options,
            Limits {
                max_duration_ms: Some(99),
                ..limits
            },
            || {
                checks += 1;
                false
            },
        );
        assert_eq!(result, Err(Error::LimitExceeded("maxDurationMs")));
        assert_eq!(checks, 1);
    }
    Ok(())
}

#[test]
fn cancellation_and_budget_stop_processing_before_the_tail() -> Result<(), Error> {
    let mut checks = 0;
    let pcm = vec![0; 960 * 100];
    let result = encode_silk_controlled(&pcm, EncodeOptions::default(), Limits::default(), || {
        checks += 1;
        checks == 3
    });
    assert_eq!(result, Err(Error::Aborted));
    assert_eq!(checks, 3);
    let mut silk = silkr_core::TENCENT_HEADER.to_vec();
    silk.extend_from_slice(&[0; 200]);
    silk.push(1);
    let decode = DecodeOptions::default();
    let limits = Limits {
        max_output_bytes: Some(960),
        ..Limits::default()
    };
    assert_eq!(
        decode_silk_with_limits(&silk, decode, limits),
        Err(Error::LimitExceeded("maxOutputBytes"))
    );
    checks = 0;
    assert_eq!(
        decode_silk_controlled(&silk, decode, Limits::default(), || {
            checks += 1;
            checks == 3
        }),
        Err(Error::Aborted)
    );
    assert_eq!(checks, 3);
    Ok(())
}
