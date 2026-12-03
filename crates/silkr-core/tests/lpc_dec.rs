use silkr_core::{InternalSampleRate, fixed};
use silkr_sys::oracle::lpc_dec as sdk;

// Compile the private production sources until the Rust codec consumes them.
#[expect(
    dead_code,
    reason = "the LPC oracle uses only the LPC and subframe limits"
)]
#[path = "../src/codec/define.rs"]
mod define;
#[expect(
    dead_code,
    reason = "the LPC oracle uses only the DSP math and sort helpers"
)]
#[path = "../src/dsp/mod.rs"]
mod dsp;
#[path = "../src/lpc"]
mod lpc {
    pub(crate) mod bandwidth;
    pub(crate) mod gain;
    #[expect(dead_code, reason = "the LPC oracle selects codebooks directly")]
    pub(crate) mod nlsf;
    pub(crate) mod pred_gain;
    pub(crate) mod synthesis;
}
#[path = "../src/tables/lsf_cos.rs"]
mod lsf_cos;
#[path = "../src/pitch/decode.rs"]
mod pitch;
#[expect(dead_code, reason = "these tests use only the decoded pitch contours")]
#[path = "../src/tables/pitch_est.rs"]
mod pitch_est;
#[path = "lpc_dec/prediction.rs"]
mod prediction;
#[path = "lpc_dec/synthesis.rs"]
mod synthesis;

mod tables {
    pub(crate) use crate::{lsf_cos, pitch_est};
    pub(crate) use silkr_core::tables::{gain, nlsf};
}

mod codec {
    pub(crate) use crate::define;
}

use define::{MAX_LPC_ORDER, MIN_LPC_ORDER, NB_SUBFR, NLSF_MSVQ_MAX_CB_STAGES};
use lpc::{gain, nlsf};
use tables::nlsf::{CB0_10, CB0_16, CB1_10, CB1_16, Codebook};

fn random_words(seed: i32) -> impl Iterator<Item = i32> {
    core::iter::successors(Some(seed), |&word| Some(fixed::rand32(word))).skip(1)
}

#[test]
fn lsf_cosine_table_matches_every_sdk_entry() {
    assert_eq!(&lsf_cos::LSF_COS_Q12, sdk::cosine_table());
}

#[test]
fn multistage_nlsf_decodes_all_codebooks() {
    compare_codebook(&CB0_10, 0);
    compare_codebook(&CB1_10, 1);
    compare_codebook(&CB0_16, 0);
    compare_codebook(&CB1_16, 1);
}

fn compare_codebook<const ORDER: usize>(book: &Codebook<ORDER>, book_index: usize) {
    let mut words = random_words(0x291f_743c);
    let mut indices = [usize::MAX; NLSF_MSVQ_MAX_CB_STAGES];
    let stage_count = book.stage_count();
    for trial in 0..256 {
        for (stage, index) in indices[..stage_count].iter_mut().enumerate() {
            let vectors = book.stage(stage).unwrap().vectors_q15.len();
            *index = match trial {
                0 => 0,
                1 => vectors - 1,
                _ => ((words.next().unwrap() as u32 >> 8) as usize) % vectors,
            };
        }
        let expected = sdk::decode_nlsf(&indices.map(|index| index as i32), book_index).unwrap();
        let actual = nlsf::decode(book, &indices).unwrap();
        assert_eq!(
            actual, expected,
            "order {ORDER}, book {book_index}, trial {trial}"
        );
        let limits = book.min_delta_q15();
        assert!(actual[0] >= limits[0]);
        assert!(actual[ORDER - 1] <= (1 << 15) - limits[ORDER]);
        for (pair, &gap) in actual.windows(2).zip(&limits[1..ORDER]) {
            assert!(pair[1] - pair[0] >= gap);
        }
    }

    assert_eq!(nlsf::decode(book, &indices[..stage_count - 1]), None);
    assert_eq!(
        sdk::decode_nlsf::<ORDER>(&[0; NLSF_MSVQ_MAX_CB_STAGES][..stage_count - 1], book_index),
        None
    );
    indices[stage_count - 1] = book.stage(stage_count - 1).unwrap().vectors_q15.len();
    assert_eq!(nlsf::decode(book, &indices), None);
    assert_eq!(
        sdk::decode_nlsf::<ORDER>(&indices.map(|index| index as i32), book_index),
        None
    );
}

#[test]
fn pitch_matches_each_lag_and_contour_at_every_rate() {
    use silkr_core::tables::pitch_lag::*;
    for (rate, lags, contours) in [
        (
            InternalSampleRate::Hz8000,
            PITCH_LAG_NB_CDF.len() - 1,
            PITCH_CONTOUR_NB_CDF.len() - 1,
        ),
        (
            InternalSampleRate::Hz12000,
            PITCH_LAG_MB_CDF.len() - 1,
            PITCH_CONTOUR_CDF.len() - 1,
        ),
        (
            InternalSampleRate::Hz16000,
            PITCH_LAG_WB_CDF.len() - 1,
            PITCH_CONTOUR_CDF.len() - 1,
        ),
        (
            InternalSampleRate::Hz24000,
            PITCH_LAG_SWB_CDF.len() - 1,
            PITCH_CONTOUR_CDF.len() - 1,
        ),
    ] {
        let khz = (rate.hz() / 1000) as i32;
        for lag in 0..lags {
            for contour in 0..contours {
                let expected = sdk::decode_pitch(lag, contour, khz).unwrap();
                assert_eq!(pitch::decode_pitch(lag, contour, rate), Some(expected));
            }
        }
        assert_eq!(pitch::decode_pitch(lags, 0, rate), None);
        assert_eq!(pitch::decode_pitch(0, contours, rate), None);
    }
}

#[test]
fn gain_quantization_matches_sdk_across_frame_boundaries() {
    let mut words = random_words(0x27e3_629d);
    let mut encoder_index = 1;
    let mut reference_index = encoder_index;
    let mut decoder_index = encoder_index;
    for frame in 0..2048 {
        let mut actual = match frame {
            0 => [0, 1, i32::MAX, 0],
            1 => [i32::MAX, 0, i32::MAX - 1, 1],
            _ => core::array::from_fn(|subframe| {
                (words.next().unwrap() & i32::MAX) >> ((frame + subframe) % 31)
            }),
        };
        let conditional = frame % 5 != 0;
        let mut expected = actual;
        let expected_indices = sdk::quantize(&mut expected, &mut reference_index, conditional);
        let actual_indices = gain::quantize(&mut actual, &mut encoder_index, conditional);
        assert_eq!(actual_indices, expected_indices.map(|index| index as usize));
        assert_eq!(actual, expected);
        assert_eq!(encoder_index, reference_index);
        assert_eq!(
            gain::dequantize(&actual_indices, &mut decoder_index, conditional),
            expected
        );
        assert_eq!(decoder_index, reference_index);
    }
}

#[test]
fn gain_dequantization_matches_sdk_for_unclamped_delta_state() {
    let mut words = random_words(0x47af_51a3);
    let mut actual_index = 63;
    let mut expected_index = actual_index;
    for frame in 0..1024 {
        let conditional = frame % 8 != 7;
        let mut indices: [usize; NB_SUBFR] = match frame {
            0 => [44; NB_SUBFR],
            7 => [0; NB_SUBFR],
            8 => [0; NB_SUBFR],
            _ => core::array::from_fn(|_| (words.next().unwrap() as u32 % 45) as usize),
        };
        if !conditional && frame != 7 {
            indices[0] = (words.next().unwrap() as u32 % 64) as usize;
        }
        let expected = sdk::dequantize(
            &indices.map(|index| index as i32),
            &mut expected_index,
            conditional,
        );
        assert_eq!(
            gain::dequantize(&indices, &mut actual_index, conditional),
            expected
        );
        assert_eq!(actual_index, expected_index);
        if frame == 0 {
            assert!(actual_index > 63);
        } else if frame == 8 {
            assert!(actual_index < 0);
        }
    }
}
