use std::env;

use silkr_core::{
    BitRate, Complexity, DecodeOptions, EncodeOptions, Encoder, FRAME_DURATION_MS, Header,
    MAX_FRAMES_PER_PACKET, MAX_PACKET_BYTES, PacketLossPercentage, Writer, decode_silk,
};

use super::{ALL_RATES, assert_structured_decode_result, fill_random, next_u32, stream_duration};

const DEFAULT_SEED: u64 = 0x63ff_759b_8150_c3f5;

#[test]
fn seeded_pcm_and_packet_mutations() {
    run_cases(DEFAULT_SEED, 64);
}

#[test]
#[ignore = "extended randomized codec and malformed input coverage"]
fn randomized_soak() {
    let seed = env::var("SILKR_SOAK_SEED")
        .map(|s| s.parse().expect("SILKR_SOAK_SEED must be a decimal u64"))
        .unwrap_or(DEFAULT_SEED);
    let cases = env::var("SILKR_SOAK_CASES")
        .map(|s| {
            s.parse()
                .expect("SILKR_SOAK_CASES must be a positive usize")
        })
        .unwrap_or(10_000);
    assert!(cases > 0);
    run_cases(seed, cases);
}

fn run_cases(seed: u64, cases: usize) {
    println!("SILKR_SOAK_SEED={seed} SILKR_SOAK_CASES={cases}");
    for index in 0..cases {
        // Each case also runs independently with this seed and a case count of one.
        let case_seed = seed.wrapping_add(index as u64);
        if let Err(failure) = std::panic::catch_unwind(|| run_case(case_seed)) {
            eprintln!("Replay case {index} with SILKR_SOAK_SEED={case_seed} SILKR_SOAK_CASES=1");
            std::panic::resume_unwind(failure);
        }
    }
}

fn run_case(mut rng: u64) {
    let rate = ALL_RATES[next_u32(&mut rng) as usize % ALL_RATES.len()];
    let frames = 1 + next_u32(&mut rng) as usize % MAX_FRAMES_PER_PACKET;
    let options = EncodeOptions {
        sample_rate: rate,
        bit_rate: BitRate::try_from(5_000 + next_u32(&mut rng) % 95_001).unwrap(),
        complexity: Complexity::try_from(next_u32(&mut rng) % 3).unwrap(),
        use_dtx: next_u32(&mut rng) & 1 != 0,
        use_in_band_fec: next_u32(&mut rng) & 1 != 0,
        packet_loss_percentage: PacketLossPercentage::try_from(next_u32(&mut rng) % 101).unwrap(),
        ..Default::default()
    };
    let decode = DecodeOptions {
        sample_rate: ALL_RATES[next_u32(&mut rng) as usize % ALL_RATES.len()],
        ..Default::default()
    };
    let header = if next_u32(&mut rng) & 1 != 0 {
        Header::Tencent
    } else {
        Header::Standard
    };
    let mut encoder = Encoder::with_packet_frames(options, frames).unwrap();
    let mut writer = Writer::new(header);
    let mut pcm = vec![0; frames * rate.samples_per_frame()];
    let packets = 2 + next_u32(&mut rng) as usize % 4;
    for _ in 0..packets {
        // Leave headroom for the main range coder on long high-rate packets.
        let shift = if frames >= 4 {
            5
        } else {
            next_u32(&mut rng) % 6
        };
        for sample in &mut pcm {
            *sample = (next_u32(&mut rng) as i16) >> shift;
        }
        let encoded = encoder.encode_packet_with_info(&pcm).unwrap();
        assert_eq!(encoded.frame_count(), frames);
        writer.write_encoded_packet(&encoded).unwrap();
    }
    let mut silk = writer.finish();
    let count = packets * frames;
    assert_eq!(stream_duration(&silk), Ok(count as u64 * FRAME_DURATION_MS));
    assert_eq!(
        decode_silk(&silk, decode).unwrap().len(),
        count * decode.sample_rate.samples_per_frame() * 2
    );

    // Exercise deep entropy decoding as well as framing errors.
    let start = match header {
        Header::Tencent => silkr_core::TENCENT_HEADER.len(),
        Header::Standard => silkr_core::STANDARD_HEADER.len(),
    } + 2;
    let index = start + next_u32(&mut rng) as usize % (silk.len() - start);
    silk[index] ^= 1 << (next_u32(&mut rng) % 8);
    assert_structured_decode_result(&silk, decode);
    assert_structured_decode_result(&silk[..index], decode);

    let mut writer = Writer::new(header);
    let len = next_u32(&mut rng) as usize % (MAX_PACKET_BYTES + 1);
    writer.push(&fill_random(&mut rng, len)).unwrap();
    assert_structured_decode_result(&writer.finish(), decode);
}
