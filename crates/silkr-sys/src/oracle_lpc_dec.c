#include "SKP_Silk_main.h"
#include "SKP_Silk_common_pitch_est_defines.h"

const SKP_Silk_NLSF_CB_struct *silkr_oracle_nlsf_codebook(size_t order, size_t book);

const SKP_int *silkr_oracle_lsf_cos_q12(void) {
    return SKP_Silk_LSFCosTab_FIX_Q12;
}

int silkr_oracle_decode_nlsf(SKP_int *output, const SKP_int *indices, size_t count,
                             size_t order, size_t book) {
    const SKP_Silk_NLSF_CB_struct *cb = silkr_oracle_nlsf_codebook(order, book);
    if (cb == NULL || count < (size_t)cb->nStages) {
        return 0;
    }
    for (SKP_int stage = 0; stage < cb->nStages; ++stage) {
        if (indices[stage] < 0 || indices[stage] >= cb->CBStages[stage].nVectors) {
            return 0;
        }
    }
    SKP_Silk_NLSF_MSVQ_decode(output, cb, indices, (SKP_int)order);
    return 1;
}

void silkr_oracle_nlsf_to_lpc(SKP_int16 *output, const SKP_int *input, SKP_int order,
                             SKP_int stable) {
    if (stable) {
        SKP_Silk_NLSF2A_stable(output, input, order);
    } else {
        SKP_Silk_NLSF2A(output, input, order);
    }
}

void silkr_oracle_lpc_synthesis(const SKP_int16 *input, const SKP_int16 *coefficients,
                                SKP_int32 gain, SKP_int32 *state, SKP_int16 *output,
                                SKP_int32 len, SKP_int order, SKP_int specialized) {
    if (specialized) {
        SKP_Silk_LPC_synthesis_order16(input, coefficients, gain, state, output, len);
    } else {
        SKP_Silk_LPC_synthesis_filter(input, coefficients, gain, state, output, len, order);
    }
}

int silkr_oracle_decode_pitch(SKP_int lag, SKP_int contour, SKP_int *output, SKP_int rate_khz) {
    SKP_int contours;
    switch (rate_khz) {
        case 8: contours = PITCH_EST_NB_CBKS_STAGE2_EXT; break;
        case 12:
        case 16:
        case 24: contours = PITCH_EST_NB_CBKS_STAGE3_MAX; break;
        default: return 0;
    }
    if (lag < 0 || lag > (PITCH_EST_MAX_LAG_MS - PITCH_EST_MIN_LAG_MS) * rate_khz ||
        contour < 0 || contour >= contours) {
        return 0;
    }
    SKP_Silk_decode_pitch(lag, contour, output, rate_khz);
    return 1;
}
