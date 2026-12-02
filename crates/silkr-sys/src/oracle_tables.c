#include <stddef.h>
#include <string.h>

#include "SKP_Silk_main.h"

typedef struct {
    const char *name;
    const void *data;
    size_t size;
} SilkrTable;

#define TABLE(symbol) { #symbol, &symbol, sizeof(symbol) }

static const SilkrTable TABLES[] = {
    TABLE(SKP_Silk_gain_CDF),
    TABLE(SKP_Silk_gain_CDF_offset),
    TABLE(SKP_Silk_delta_gain_CDF),
    TABLE(SKP_Silk_delta_gain_CDF_offset),
    TABLE(SKP_Silk_LTP_per_index_CDF),
    TABLE(SKP_Silk_LTP_per_index_CDF_offset),
    TABLE(SKP_Silk_LTP_gain_CDF_offsets),
    TABLE(SKP_Silk_LTP_gain_middle_avg_RD_Q14),
    TABLE(SKP_Silk_LTP_vq_sizes),
    TABLE(TargetRate_table_NB),
    TABLE(TargetRate_table_MB),
    TABLE(TargetRate_table_WB),
    TABLE(TargetRate_table_SWB),
    TABLE(SNR_table_Q1),
    TABLE(SNR_table_one_bit_per_sample_Q7),
    TABLE(SKP_Silk_SWB_detect_B_HP_Q13),
    TABLE(SKP_Silk_SWB_detect_A_HP_Q13),
    TABLE(SKP_Silk_Dec_A_HP_24),
    TABLE(SKP_Silk_Dec_B_HP_24),
    TABLE(SKP_Silk_Dec_A_HP_16),
    TABLE(SKP_Silk_Dec_B_HP_16),
    TABLE(SKP_Silk_Dec_A_HP_12),
    TABLE(SKP_Silk_Dec_B_HP_12),
    TABLE(SKP_Silk_Dec_A_HP_8),
    TABLE(SKP_Silk_Dec_B_HP_8),
    TABLE(SKP_Silk_lsb_CDF),
    TABLE(SKP_Silk_LTPscale_CDF),
    TABLE(SKP_Silk_LTPscale_offset),
    TABLE(SKP_Silk_vadflag_CDF),
    TABLE(SKP_Silk_vadflag_offset),
    TABLE(SKP_Silk_SamplingRates_table),
    TABLE(SKP_Silk_SamplingRates_CDF),
    TABLE(SKP_Silk_SamplingRates_offset),
    TABLE(SKP_Silk_NLSF_interpolation_factor_CDF),
    TABLE(SKP_Silk_NLSF_interpolation_factor_offset),
    TABLE(SKP_Silk_FrameTermination_CDF),
    TABLE(SKP_Silk_FrameTermination_offset),
    TABLE(SKP_Silk_Seed_CDF),
    TABLE(SKP_Silk_Seed_offset),
    TABLE(SKP_Silk_Quantization_Offsets_Q10),
    TABLE(SKP_Silk_LTPScales_table_Q14),
    TABLE(SKP_Silk_Transition_LP_B_Q28),
    TABLE(SKP_Silk_Transition_LP_A_Q28),
    TABLE(SKP_Silk_pitch_lag_NB_CDF),
    TABLE(SKP_Silk_pitch_lag_NB_CDF_offset),
    TABLE(SKP_Silk_pitch_contour_NB_CDF),
    TABLE(SKP_Silk_pitch_contour_NB_CDF_offset),
    TABLE(SKP_Silk_pitch_lag_MB_CDF),
    TABLE(SKP_Silk_pitch_lag_MB_CDF_offset),
    TABLE(SKP_Silk_pitch_lag_WB_CDF),
    TABLE(SKP_Silk_pitch_lag_WB_CDF_offset),
    TABLE(SKP_Silk_pitch_lag_SWB_CDF),
    TABLE(SKP_Silk_pitch_lag_SWB_CDF_offset),
    TABLE(SKP_Silk_pitch_contour_CDF),
    TABLE(SKP_Silk_pitch_contour_CDF_offset),
    TABLE(SKP_Silk_pitch_delta_CDF),
    TABLE(SKP_Silk_pitch_delta_CDF_offset),
    TABLE(SKP_Silk_max_pulses_table),
    TABLE(SKP_Silk_pulses_per_block_CDF),
    TABLE(SKP_Silk_pulses_per_block_CDF_offset),
    TABLE(SKP_Silk_pulses_per_block_BITS_Q6),
    TABLE(SKP_Silk_rate_levels_CDF),
    TABLE(SKP_Silk_rate_levels_CDF_offset),
    TABLE(SKP_Silk_rate_levels_BITS_Q6),
    TABLE(SKP_Silk_shell_code_table0),
    TABLE(SKP_Silk_shell_code_table1),
    TABLE(SKP_Silk_shell_code_table2),
    TABLE(SKP_Silk_shell_code_table3),
    TABLE(SKP_Silk_shell_code_table_offsets),
    TABLE(SKP_Silk_sign_CDF),
    TABLE(SKP_Silk_type_offset_CDF),
    TABLE(SKP_Silk_type_offset_CDF_offset),
    TABLE(SKP_Silk_type_offset_joint_CDF),
};

const void *silkr_oracle_table(const char *name, size_t *size) {
    for (size_t i = 0; i < sizeof(TABLES) / sizeof(TABLES[0]); ++i) {
        if (strcmp(name, TABLES[i].name) == 0) {
            *size = TABLES[i].size;
            return TABLES[i].data;
        }
    }
    return NULL;
}

enum SilkrLtpField { LTP_CDF, LTP_RATES, LTP_VECTORS };

const void *silkr_oracle_ltp(size_t book, int field, size_t *size) {
    if (book >= NB_LTP_CBKS) {
        return NULL;
    }
    size_t count = (size_t)SKP_Silk_LTP_vq_sizes[book];
    switch (field) {
        case LTP_CDF:
            *size = (count + 1) * sizeof(SKP_uint16);
            return SKP_Silk_LTP_gain_CDF_ptrs[book];
        case LTP_RATES:
            *size = count * sizeof(SKP_int16);
            return SKP_Silk_LTP_gain_BITS_Q6_ptrs[book];
        case LTP_VECTORS:
            *size = count * LTP_ORDER * sizeof(SKP_int16);
            return SKP_Silk_LTP_vq_ptrs_Q14[book];
        default:
            return NULL;
    }
}

enum SilkrNlsfField { NLSF_MIN_DELTA, NLSF_VECTORS, NLSF_RATES, NLSF_CDF, NLSF_MIDDLE };

const SKP_Silk_NLSF_CB_struct *silkr_oracle_nlsf_codebook(size_t order, size_t book) {
    static const SKP_Silk_NLSF_CB_struct *const BOOKS_10[] = {
        &SKP_Silk_NLSF_CB0_10, &SKP_Silk_NLSF_CB1_10
    };
    static const SKP_Silk_NLSF_CB_struct *const BOOKS_16[] = {
        &SKP_Silk_NLSF_CB0_16, &SKP_Silk_NLSF_CB1_16
    };
    if (book >= 2) {
        return NULL;
    }
    switch (order) {
        case 10:
            return BOOKS_10[book];
        case 16:
            return BOOKS_16[book];
        default:
            return NULL;
    }
}

size_t silkr_oracle_nlsf_stage_count(size_t order, size_t book) {
    const SKP_Silk_NLSF_CB_struct *cb = silkr_oracle_nlsf_codebook(order, book);
    return cb == NULL ? 0 : (size_t)cb->nStages;
}

const void *silkr_oracle_nlsf(size_t order, size_t book, size_t stage, int field, size_t *size) {
    const SKP_Silk_NLSF_CB_struct *cb = silkr_oracle_nlsf_codebook(order, book);
    if (cb == NULL) {
        return NULL;
    }
    if (field == NLSF_MIN_DELTA) {
        *size = (order + 1) * sizeof(SKP_int);
        return cb->NDeltaMin_Q15;
    }
    if (stage >= (size_t)cb->nStages) {
        return NULL;
    }
    const SKP_Silk_NLSF_CBS *info = &cb->CBStages[stage];
    size_t count = (size_t)info->nVectors;
    switch (field) {
        case NLSF_VECTORS:
            *size = count * order * sizeof(SKP_int16);
            return info->CB_NLSF_Q15;
        case NLSF_RATES:
            *size = count * sizeof(SKP_int16);
            return info->Rates_Q5;
        case NLSF_CDF:
            *size = (count + 1) * sizeof(SKP_uint16);
            return cb->StartPtr[stage];
        case NLSF_MIDDLE:
            *size = sizeof(SKP_int);
            return &cb->MiddleIx[stage];
        default:
            return NULL;
    }
}
