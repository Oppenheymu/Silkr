/* Reference calls into the vendored NLSF encoder and LPC search. */

#include "SKP_Silk_main_FIX.h"
#include "SKP_Silk_setup_complexity.h"

const SKP_Silk_NLSF_CB_struct *silkr_oracle_nlsf_codebook(size_t order, size_t book);

void silkr_oracle_encode_nlsf(SKP_int *indices, SKP_int *frequencies,
                             const SKP_int *previous, const SKP_int *weights,
                             SKP_int order, SKP_int signal, SKP_int complexity,
                             SKP_int rate_weight, SKP_int fluctuation_weight,
                             SKP_int deactivate_fluctuation) {
    static const SKP_int survivors[] = {
        MAX_NLSF_MSVQ_SURVIVORS_LC_MODE,
        MAX_NLSF_MSVQ_SURVIVORS_MC_MODE,
        MAX_NLSF_MSVQ_SURVIVORS
    };
    const SKP_Silk_NLSF_CB_struct *book = silkr_oracle_nlsf_codebook(order, signal);
    SKP_Silk_NLSF_MSVQ_encode_FIX(indices, frequencies, book, previous, weights,
        rate_weight, fluctuation_weight, survivors[complexity], order, deactivate_fluctuation);
}

typedef struct {
    SKP_int signal;
    SKP_int complexity;
    SKP_int speech_activity_q8;
    SKP_int sparseness_q8;
    SKP_int use_interpolation;
    SKP_int interpolation_q2;
    SKP_int first_frame_after_reset;
} silkr_nlsf_settings;

void silkr_oracle_process_nlsfs(SKP_int *indices, SKP_int16 *coefficients,
                               SKP_int *frequencies, const SKP_int *previous,
                               SKP_int rate_khz, SKP_int order,
                               const silkr_nlsf_settings *settings) {
    SKP_Silk_encoder_state_FIX encoder = {0};
    SKP_Silk_encoder_control_FIX control = {0};
    encoder.sCmn.fs_kHz = rate_khz;
    encoder.sCmn.predictLPCOrder = order;
    encoder.sCmn.psNLSF_CB[0] = silkr_oracle_nlsf_codebook(order, 0);
    encoder.sCmn.psNLSF_CB[1] = silkr_oracle_nlsf_codebook(order, 1);
    SKP_Silk_setup_complexity(&encoder.sCmn, settings->complexity);
    encoder.sCmn.useInterpolatedNLSFs = settings->use_interpolation;
    encoder.sCmn.first_frame_after_reset = settings->first_frame_after_reset;
    encoder.speech_activity_Q8 = settings->speech_activity_q8;
    SKP_memcpy(encoder.sPred.prev_NLSFq_Q15, previous, order * sizeof(*previous));
    control.sCmn.sigtype = settings->signal;
    control.sCmn.NLSFInterpCoef_Q2 = settings->interpolation_q2;
    control.sparseness_Q8 = settings->sparseness_q8;
    SKP_Silk_process_NLSFs_FIX(&encoder, &control, frequencies);
    SKP_memcpy(indices, control.sCmn.NLSFIndices, sizeof(control.sCmn.NLSFIndices));
    SKP_memcpy(coefficients, control.PredCoef_Q12[0], order * sizeof(*coefficients));
    SKP_memcpy(coefficients + order, control.PredCoef_Q12[1], order * sizeof(*coefficients));
}

/* Reuse the session 07 guards for the divisions inside Burg and A2NLSF. */
void silkr_oracle_burg(SKP_int32 *residual, SKP_int *q, SKP_int32 *coefficients,
                       const SKP_int16 *input, SKP_int length, SKP_int count,
                       SKP_int32 noise, SKP_int order, int *valid);
void silkr_oracle_a2nlsf(SKP_int *output, SKP_int32 *coefficients, SKP_int order, int *valid);

#define SKP_Silk_burg_modified(...) silkr_oracle_burg(__VA_ARGS__, valid)
#define SKP_Silk_A2NLSF(...) silkr_oracle_a2nlsf(__VA_ARGS__, valid)
#define SKP_Silk_find_LPC_FIX(...) silkr_oracle_find_lpc(__VA_ARGS__, int *valid)
#include "SKP_Silk_find_LPC_FIX.c"
#undef SKP_Silk_find_LPC_FIX
#undef SKP_Silk_A2NLSF
#undef SKP_Silk_burg_modified
