use super::{random, sdk};
use crate::codec::define::MAX_PACKET_BYTES;
use crate::entropy::range::{RangeDecoder, RangeEncoder, RangeError};
use alloc::vec::Vec;

const RANGE_MODELS: [[u16; 4]; 3] = [
    [0, 1, 65534, 65535],
    [0, 7000, 24000, 65535],
    [0, 32767, 32768, 65535],
];

fn decode_range(models: &[u8], payload: &[u8]) -> Result<(Vec<i32>, Vec<i32>), i32> {
    let mut coder = RangeDecoder::new(payload).map_err(|error| error as i32)?;
    let mut symbols = Vec::new();
    let mut bits = Vec::new();
    for (i, &model) in models.iter().enumerate() {
        let symbol = coder
            .decode(&RANGE_MODELS[model as usize], 1 + (i & 1))
            .map_err(|error| error as i32)?;
        symbols.push(symbol as i32);
        bits.push(coder.bit_length().unwrap() as i32);
    }
    coder.check_padding().map_err(|error| error as i32)?;
    Ok((symbols, bits))
}

#[test]
fn range_matches_sdk_symbol_lengths_and_wrap_up() {
    let mut seed = 0x2c91_adef;
    for length in [0, 1, 2, 3, 4, 20, 73, 250, 600] {
        for pattern in 0..4 {
            let models: Vec<_> = (0..length).map(|_| random(&mut seed, 3) as u8).collect();
            let symbols: Vec<_> = (0..length)
                .map(|_| {
                    if pattern < 3 {
                        pattern
                    } else {
                        random(&mut seed, 3) as u8
                    }
                })
                .collect();
            let (expected, expected_bits) =
                sdk::range_encode(&models, &symbols, MAX_PACKET_BYTES).unwrap();
            let mut output = [0xa5; MAX_PACKET_BYTES];
            let mut encoder = RangeEncoder::new(&mut output);
            for (i, (&model, &symbol)) in models.iter().zip(&symbols).enumerate() {
                encoder
                    .encode(symbol as usize, &RANGE_MODELS[model as usize])
                    .unwrap();
                assert_eq!(encoder.bit_length().unwrap(), expected_bits[i] as usize);
            }
            let len = encoder.finish().unwrap();
            assert_eq!(&output[..len], expected);
            assert!(output[len..].iter().all(|&byte| byte == 0xa5));
            let actual = decode_range(&models, &output[..len]).unwrap();
            assert_eq!(actual, sdk::range_decode(&models, &expected).unwrap());
            assert_eq!(
                actual.0,
                symbols.into_iter().map(i32::from).collect::<Vec<_>>()
            );
        }
    }
}

#[test]
fn range_matches_sdk_errors_and_preserves_the_first_failure() {
    let models = [0; 40];
    let symbols = [2; 40];
    let (packet, _) = sdk::range_encode(&models, &symbols, MAX_PACKET_BYTES).unwrap();
    let corrupt = [u8::MAX; 4];
    for payload in [
        &packet[..0],
        &packet[..1],
        &packet[..2],
        &packet[..3],
        &packet[..packet.len() - 1],
        &corrupt,
        &[0; MAX_PACKET_BYTES + 1],
    ] {
        let expected = sdk::range_decode(&models, payload);
        assert_eq!(decode_range(&models, payload), expected);
    }
    for capacity in [0, 1, 2, packet.len() - 1] {
        let mut buf = [0xa5; MAX_PACKET_BYTES];
        let mut encoder = RangeEncoder::new(&mut buf[..capacity]);
        let result = models.iter().zip(symbols).try_for_each(|(&model, symbol)| {
            encoder.encode(symbol as usize, &RANGE_MODELS[model as usize])
        });
        if let Err(error) = result {
            assert_eq!(encoder.encode(usize::MAX, &[]), Err(error));
        }
        let result = encoder.finish().map_err(|error| error as i32);
        assert_eq!(
            result,
            sdk::range_encode(&models, &symbols, capacity).map(|(bytes, _)| bytes.len())
        );
        assert!(buf[capacity..].iter().all(|&byte| byte == 0xa5));
    }
    let mut decoder = RangeDecoder::new(&corrupt).unwrap();
    assert_eq!(
        decoder.decode(&RANGE_MODELS[0], 1),
        Err(RangeError::CdfOutOfRange)
    );
    assert_eq!(decoder.check_padding(), Err(RangeError::CdfOutOfRange));
    let (mut padded, _) = sdk::range_encode(&[], &[], MAX_PACKET_BYTES).unwrap();
    padded[0] &= !1;
    let error = Err(RangeError::DecoderCheckFailed as i32);
    assert_eq!(sdk::range_decode(&[], &padded), error);
    assert_eq!(decode_range(&[], &padded), error);
    let mut output = [0; 8];
    let mut encoder = RangeEncoder::new(&mut output);
    assert_eq!(
        encoder.encode(0, &[0, 0, u16::MAX]),
        Err(RangeError::ZeroIntervalWidth)
    );
    assert_eq!(encoder.finish(), Err(RangeError::ZeroIntervalWidth));
}
