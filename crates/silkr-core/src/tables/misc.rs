//! Sampling, frame control, bit rate, and filter tables.

// Derived from SKP_Silk_tables_other.c in the Skype SILK SDK 1.0.9.
// Copyright (c) 2006-2012, Skype Limited. See NOTICE for license terms.

pub(crate) static TARGET_RATE_TABLE_NB: [i32; 8] =
    [0, 8000, 9000, 11000, 13000, 16000, 22000, 100000];

pub(crate) static TARGET_RATE_TABLE_MB: [i32; 8] =
    [0, 10000, 12000, 14000, 17000, 21000, 28000, 100000];

pub(crate) static TARGET_RATE_TABLE_WB: [i32; 8] =
    [0, 11000, 14000, 17000, 21000, 26000, 36000, 100000];

pub(crate) static TARGET_RATE_TABLE_SWB: [i32; 8] =
    [0, 13000, 16000, 19000, 25000, 32000, 46000, 100000];

pub(crate) static SNR_TABLE_Q1: [i32; 8] = [19, 31, 35, 39, 43, 47, 54, 64];

pub(crate) static SWB_DETECT_B_HP_Q13: [[i16; 3]; 3] =
    [[575, -948, 575], [575, -221, 575], [575, 104, 575]];

pub(crate) static SWB_DETECT_A_HP_Q13: [[i16; 2]; 3] =
    [[14613, 6868], [12883, 7337], [11586, 7911]];

pub(crate) static DEC_A_HP_24: [i16; 2] = [-16220, 8030];

pub(crate) static DEC_B_HP_24: [i16; 3] = [8000, -16000, 8000];

pub(crate) static DEC_A_HP_16: [i16; 2] = [-16127, 7940];

pub(crate) static DEC_B_HP_16: [i16; 3] = [8000, -16000, 8000];

pub(crate) static DEC_A_HP_12: [i16; 2] = [-16043, 7859];

pub(crate) static DEC_B_HP_12: [i16; 3] = [8000, -16000, 8000];

pub(crate) static DEC_A_HP_8: [i16; 2] = [-15885, 7710];

pub(crate) static DEC_B_HP_8: [i16; 3] = [8000, -16000, 8000];

pub(crate) static LSB_CDF: [u16; 3] = [0, 40000, 65535];

pub(crate) static LTP_SCALE_CDF: [u16; 4] = [0, 32000, 48000, 65535];

pub(crate) const LTP_SCALE_OFFSET: i32 = 2;

pub(crate) static VAD_FLAG_CDF: [u16; 3] = [0, 22000, 65535];

pub(crate) const VAD_FLAG_OFFSET: i32 = 1;

pub(crate) static SAMPLING_RATES_KHZ: [i32; 4] = [8, 12, 16, 24];

pub(crate) static SAMPLING_RATES_CDF: [u16; 5] = [0, 16000, 32000, 48000, 65535];

pub(crate) const SAMPLING_RATES_OFFSET: i32 = 2;

pub(crate) static NLSF_INTERPOLATION_FACTOR_CDF: [u16; 6] = [0, 3706, 8703, 19226, 30926, 65535];

pub(crate) const NLSF_INTERPOLATION_FACTOR_OFFSET: i32 = 4;

pub(crate) static FRAME_TERMINATION_CDF: [u16; 5] = [0, 20000, 45000, 56000, 65535];

pub(crate) const FRAME_TERMINATION_OFFSET: i32 = 2;

pub(crate) static SEED_CDF: [u16; 5] = [0, 16384, 32768, 49152, 65535];

pub(crate) const SEED_OFFSET: i32 = 2;

pub(crate) static QUANTIZATION_OFFSETS_Q10: [[i16; 2]; 2] = [[32, 100], [100, 256]];

pub(crate) static LTP_SCALES_Q14: [i16; 3] = [15565, 11469, 8192];

pub(crate) static TRANSITION_LP_B_Q28: [[i32; 3]; 5] = [
    [250767114, 501534038, 250767114],
    [209867381, 419732057, 209867381],
    [170987846, 341967853, 170987846],
    [131531482, 263046905, 131531482],
    [89306658, 178584282, 89306658],
];

pub(crate) static TRANSITION_LP_A_Q28: [[i32; 2]; 5] = [
    [506393414, 239854379],
    [411067935, 169683996],
    [306733530, 116694253],
    [185807084, 77959395],
    [35497197, 57401098],
];
