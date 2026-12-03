use super::{Harness, RATES, entropy, frame_length, sdk, to_rust_control};
use crate::decoder::cng;
use alloc::vec;

#[test]
fn comfort_noise_mixes_with_saturation_in_both_directions() {
    for rate in RATES {
        let mut h = Harness::new();
        let input = vec![0; frame_length(rate)];
        let silence = entropy::encode_pcm(rate.hz() as i32 / 1000, &input).unwrap();
        let (mut control, pulses) = h.parameters(&silence);
        h.advance(&mut control, Some(&pulses));

        h.rust.loss_count = 1;
        h.native.loss_count = 1;
        h.rust.cng.smoothed_gain_q16 = 1 << 16;
        h.native.cng.smoothed_gain_q16 = h.rust.cng.smoothed_gain_q16;
        for bound in [i16::MIN, i16::MAX] {
            h.rust.cng.excitation_q10.fill(i32::from(bound) << 10);
            h.native.cng.excitation_q10 = h.rust.cng.excitation_q10;
            h.rust.cng.synthesis_q14.fill(0);
            h.native.cng.synthesis_q14.fill(0);
            let mut actual =
                vec![if bound < 0 { bound + 1 } else { bound - 1 }; h.rust.frame_length()];
            let mut expected = actual.clone();
            assert!(cng::process(
                &mut h.rust,
                &to_rust_control(&control),
                &mut actual
            ));
            assert!(sdk::run(
                &mut h.native,
                &mut control,
                sdk::Stage::Cng,
                &mut expected
            ));
            assert_eq!(actual, expected);
            assert!(actual.contains(&bound));
            h.compare_state("saturate comfort noise mix");
        }
    }
}
