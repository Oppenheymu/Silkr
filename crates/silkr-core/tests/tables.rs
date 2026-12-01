use std::ffi::CStr;
use std::fmt::Display;

use silkr_core::tables::{gain, ltp, misc, nlsf, pitch_lag, pulses, sign, type_offset};
use silkr_sys::oracle::tables::{self as sdk, LtpField, NlsfField};

#[test]
fn scalar_and_array_tables_match_the_sdk() {
    macro_rules! compare {
        ($($symbol:literal => $table:path),+ $(,)?) => {
            $(
                compare_table($symbol, &$table);
            )+
        };
    }
    compare!(
        c"SKP_Silk_gain_CDF" => gain::GAIN_CDF,
        c"SKP_Silk_gain_CDF_offset" => gain::GAIN_CDF_OFFSET,
        c"SKP_Silk_delta_gain_CDF" => gain::DELTA_GAIN_CDF,
        c"SKP_Silk_delta_gain_CDF_offset" => gain::DELTA_GAIN_CDF_OFFSET,
        c"SKP_Silk_LTP_per_index_CDF" => ltp::LTP_PER_INDEX_CDF,
        c"SKP_Silk_LTP_per_index_CDF_offset" => ltp::LTP_PER_INDEX_CDF_OFFSET,
        c"SKP_Silk_LTP_gain_CDF_offsets" => ltp::LTP_GAIN_CDF_OFFSETS,
        c"SKP_Silk_LTP_gain_middle_avg_RD_Q14" => ltp::LTP_GAIN_MIDDLE_AVG_RD_Q14,
        c"SKP_Silk_LTP_vq_sizes" => ltp::LTP_VQ_SIZES,
        c"TargetRate_table_NB" => misc::TARGET_RATE_TABLE_NB,
        c"TargetRate_table_MB" => misc::TARGET_RATE_TABLE_MB,
        c"TargetRate_table_WB" => misc::TARGET_RATE_TABLE_WB,
        c"TargetRate_table_SWB" => misc::TARGET_RATE_TABLE_SWB,
        c"SNR_table_Q1" => misc::SNR_TABLE_Q1,
        c"SNR_table_one_bit_per_sample_Q7" => misc::SNR_TABLE_ONE_BIT_PER_SAMPLE_Q7,
        c"SKP_Silk_SWB_detect_B_HP_Q13" => misc::SWB_DETECT_B_HP_Q13,
        c"SKP_Silk_SWB_detect_A_HP_Q13" => misc::SWB_DETECT_A_HP_Q13,
        c"SKP_Silk_Dec_A_HP_24" => misc::DEC_A_HP_24,
        c"SKP_Silk_Dec_B_HP_24" => misc::DEC_B_HP_24,
        c"SKP_Silk_Dec_A_HP_16" => misc::DEC_A_HP_16,
        c"SKP_Silk_Dec_B_HP_16" => misc::DEC_B_HP_16,
        c"SKP_Silk_Dec_A_HP_12" => misc::DEC_A_HP_12,
        c"SKP_Silk_Dec_B_HP_12" => misc::DEC_B_HP_12,
        c"SKP_Silk_Dec_A_HP_8" => misc::DEC_A_HP_8,
        c"SKP_Silk_Dec_B_HP_8" => misc::DEC_B_HP_8,
        c"SKP_Silk_lsb_CDF" => misc::LSB_CDF,
        c"SKP_Silk_LTPscale_CDF" => misc::LTP_SCALE_CDF,
        c"SKP_Silk_LTPscale_offset" => misc::LTP_SCALE_OFFSET,
        c"SKP_Silk_vadflag_CDF" => misc::VAD_FLAG_CDF,
        c"SKP_Silk_vadflag_offset" => misc::VAD_FLAG_OFFSET,
        c"SKP_Silk_SamplingRates_table" => misc::SAMPLING_RATES_KHZ,
        c"SKP_Silk_SamplingRates_CDF" => misc::SAMPLING_RATES_CDF,
        c"SKP_Silk_SamplingRates_offset" => misc::SAMPLING_RATES_OFFSET,
        c"SKP_Silk_NLSF_interpolation_factor_CDF" => misc::NLSF_INTERPOLATION_FACTOR_CDF,
        c"SKP_Silk_NLSF_interpolation_factor_offset" => misc::NLSF_INTERPOLATION_FACTOR_OFFSET,
        c"SKP_Silk_FrameTermination_CDF" => misc::FRAME_TERMINATION_CDF,
        c"SKP_Silk_FrameTermination_offset" => misc::FRAME_TERMINATION_OFFSET,
        c"SKP_Silk_Seed_CDF" => misc::SEED_CDF,
        c"SKP_Silk_Seed_offset" => misc::SEED_OFFSET,
        c"SKP_Silk_Quantization_Offsets_Q10" => misc::QUANTIZATION_OFFSETS_Q10,
        c"SKP_Silk_LTPScales_table_Q14" => misc::LTP_SCALES_Q14,
        c"SKP_Silk_Transition_LP_B_Q28" => misc::TRANSITION_LP_B_Q28,
        c"SKP_Silk_Transition_LP_A_Q28" => misc::TRANSITION_LP_A_Q28,
        c"SKP_Silk_pitch_lag_NB_CDF" => pitch_lag::PITCH_LAG_NB_CDF,
        c"SKP_Silk_pitch_lag_NB_CDF_offset" => pitch_lag::PITCH_LAG_NB_CDF_OFFSET,
        c"SKP_Silk_pitch_contour_NB_CDF" => pitch_lag::PITCH_CONTOUR_NB_CDF,
        c"SKP_Silk_pitch_contour_NB_CDF_offset" => pitch_lag::PITCH_CONTOUR_NB_CDF_OFFSET,
        c"SKP_Silk_pitch_lag_MB_CDF" => pitch_lag::PITCH_LAG_MB_CDF,
        c"SKP_Silk_pitch_lag_MB_CDF_offset" => pitch_lag::PITCH_LAG_MB_CDF_OFFSET,
        c"SKP_Silk_pitch_lag_WB_CDF" => pitch_lag::PITCH_LAG_WB_CDF,
        c"SKP_Silk_pitch_lag_WB_CDF_offset" => pitch_lag::PITCH_LAG_WB_CDF_OFFSET,
        c"SKP_Silk_pitch_lag_SWB_CDF" => pitch_lag::PITCH_LAG_SWB_CDF,
        c"SKP_Silk_pitch_lag_SWB_CDF_offset" => pitch_lag::PITCH_LAG_SWB_CDF_OFFSET,
        c"SKP_Silk_pitch_contour_CDF" => pitch_lag::PITCH_CONTOUR_CDF,
        c"SKP_Silk_pitch_contour_CDF_offset" => pitch_lag::PITCH_CONTOUR_CDF_OFFSET,
        c"SKP_Silk_pitch_delta_CDF" => pitch_lag::PITCH_DELTA_CDF,
        c"SKP_Silk_pitch_delta_CDF_offset" => pitch_lag::PITCH_DELTA_CDF_OFFSET,
        c"SKP_Silk_max_pulses_table" => pulses::MAX_PULSES_TABLE,
        c"SKP_Silk_pulses_per_block_CDF" => pulses::PULSES_PER_BLOCK_CDF,
        c"SKP_Silk_pulses_per_block_CDF_offset" => pulses::PULSES_PER_BLOCK_CDF_OFFSET,
        c"SKP_Silk_pulses_per_block_BITS_Q6" => pulses::PULSES_PER_BLOCK_BITS_Q6,
        c"SKP_Silk_rate_levels_CDF" => pulses::RATE_LEVELS_CDF,
        c"SKP_Silk_rate_levels_CDF_offset" => pulses::RATE_LEVELS_CDF_OFFSET,
        c"SKP_Silk_rate_levels_BITS_Q6" => pulses::RATE_LEVELS_BITS_Q6,
        c"SKP_Silk_shell_code_table0" => pulses::SHELL_CODE_TABLE_0,
        c"SKP_Silk_shell_code_table1" => pulses::SHELL_CODE_TABLE_1,
        c"SKP_Silk_shell_code_table2" => pulses::SHELL_CODE_TABLE_2,
        c"SKP_Silk_shell_code_table3" => pulses::SHELL_CODE_TABLE_3,
        c"SKP_Silk_shell_code_table_offsets" => pulses::SHELL_CODE_TABLE_OFFSETS,
        c"SKP_Silk_sign_CDF" => sign::SIGN_CDF,
        c"SKP_Silk_type_offset_CDF" => type_offset::TYPE_OFFSET_CDF,
        c"SKP_Silk_type_offset_CDF_offset" => type_offset::TYPE_OFFSET_CDF_OFFSET,
        c"SKP_Silk_type_offset_joint_CDF" => type_offset::TYPE_OFFSET_JOINT_CDF,
    );
}

#[test]
fn ltp_codebook_views_match_the_sdk() {
    for index in 0..ltp::LTP_VQ_SIZES.len() {
        let count = ltp::LTP_VQ_SIZES[index] as usize;
        assert_eq!(ltp::GAIN_VECTORS_Q14[index].len(), count);
        assert_eq!(ltp::GAIN_RATES_Q6[index].len(), count);
        assert_eq!(ltp::GAIN_CDFS[index].len(), count + 1);
        compare_ltp(index, LtpField::Cdf, ltp::GAIN_CDFS[index]);
        compare_ltp(index, LtpField::Rates, ltp::GAIN_RATES_Q6[index]);
        compare_ltp(index, LtpField::Vectors, ltp::GAIN_VECTORS_Q14[index]);
    }
}

#[test]
fn nlsf_codebook_stages_match_the_sdk() {
    compare_codebook(&nlsf::CB0_10, 0);
    compare_codebook(&nlsf::CB1_10, 1);
    compare_codebook(&nlsf::CB0_16, 0);
    compare_codebook(&nlsf::CB1_16, 1);
}

fn compare_codebook<const ORDER: usize>(codebook: &nlsf::Codebook<ORDER>, book: usize) {
    let stage_count = sdk::nlsf_stage_count(ORDER, book);
    assert_eq!(codebook.stage_count(), stage_count);
    assert!(codebook.stage(stage_count).is_none());
    compare_nlsf(
        ORDER,
        book,
        0,
        NlsfField::MinDelta,
        codebook.min_delta_q15(),
    );
    for index in 0..stage_count {
        let stage = codebook.stage(index).unwrap();
        compare_nlsf(ORDER, book, index, NlsfField::Vectors, stage.vectors_q15);
        compare_nlsf(ORDER, book, index, NlsfField::Rates, stage.rates_q5);
        compare_nlsf(ORDER, book, index, NlsfField::Cdf, stage.cdf);
        compare_nlsf(
            ORDER,
            book,
            index,
            NlsfField::MiddleIndex,
            &(stage.middle_index as i32),
        );
    }
}

fn compare_table(name: &CStr, values: &(impl RomBytes + ?Sized)) {
    let label = name.to_string_lossy();
    let expected = sdk::by_symbol(name).unwrap_or_else(|| panic!("missing SDK table {label}"));
    compare_bytes(values, expected, label);
}

fn compare_ltp(index: usize, field: LtpField, values: &(impl RomBytes + ?Sized)) {
    let expected = sdk::ltp(index, field).expect("missing SDK LTP table");
    compare_bytes(
        values,
        expected,
        format_args!("LTP codebook {index} {field:?}"),
    );
}

fn compare_nlsf(
    order: usize,
    book: usize,
    stage: usize,
    field: NlsfField,
    values: &(impl RomBytes + ?Sized),
) {
    let expected = sdk::nlsf(order, book, stage, field).expect("missing SDK NLSF table");
    compare_bytes(
        values,
        expected,
        format_args!("NLSF order {order}, codebook {book}, stage {stage}, {field:?}"),
    );
}

fn compare_bytes(values: &(impl RomBytes + ?Sized), expected: &[u8], label: impl Display) {
    let mut actual = Vec::with_capacity(expected.len());
    values.append_bytes(&mut actual);
    assert_eq!(actual.len(), expected.len(), "{label} size");
    if let Some(index) = actual.iter().zip(expected).position(|(a, b)| a != b) {
        panic!(
            "{label} differs at byte {index}: Rust {}, C {}",
            actual[index], expected[index]
        );
    }
}

trait RomBytes {
    fn append_bytes(&self, output: &mut Vec<u8>);
}

macro_rules! scalar_bytes {
    ($($type:ty),+ $(,)?) => {
        $(
            impl RomBytes for $type {
                fn append_bytes(&self, output: &mut Vec<u8>) {
                    output.extend_from_slice(&self.to_ne_bytes());
                }
            }
        )+
    };
}

scalar_bytes!(u16, i16, i32);

impl<T: RomBytes> RomBytes for [T] {
    fn append_bytes(&self, output: &mut Vec<u8>) {
        for value in self {
            value.append_bytes(output);
        }
    }
}

impl<T: RomBytes, const N: usize> RomBytes for [T; N] {
    fn append_bytes(&self, output: &mut Vec<u8>) {
        self.as_slice().append_bytes(output);
    }
}
