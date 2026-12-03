/* Reference calls into the vendored pitch estimator. */

#include "SKP_Silk_main_FIX.h"
#include "SKP_Silk_common_pitch_est_defines.h"
#include "SKP_Silk_setup_complexity.h"

typedef struct {
    SKP_int16 stage2[PITCH_EST_NB_SUBFR][PITCH_EST_NB_CBKS_STAGE2_EXT];
    SKP_int16 stage3[PITCH_EST_NB_SUBFR][PITCH_EST_NB_CBKS_STAGE3_MAX];
    SKP_int16 offsets[SKP_Silk_PITCH_EST_MAX_COMPLEX + 1];
    SKP_int16 sizes[SKP_Silk_PITCH_EST_MAX_COMPLEX + 1];
    SKP_int16 ranges[SKP_Silk_PITCH_EST_MAX_COMPLEX + 1][PITCH_EST_NB_SUBFR][2];
} silkr_pitch_tables;

typedef struct {
    SKP_int rate_khz;
    SKP_int complexity;
    SKP_int speech_activity_q8;
    SKP_int previous_signal;
    SKP_int input_tilt_q15;
} silkr_pitch_settings;

typedef struct {
    SKP_int signal;
    SKP_int pitch_out[NB_SUBFR];
    SKP_int lag_index;
    SKP_int contour_index;
    SKP_int correlation_q15;
    SKP_int previous_lag;
    SKP_int32 prediction_gain_q16;
} silkr_pitch_result;

void silkr_oracle_pitch_tables(silkr_pitch_tables *tables) {
    SKP_memcpy(tables->stage2, SKP_Silk_CB_lags_stage2, sizeof(tables->stage2));
    SKP_memcpy(tables->stage3, SKP_Silk_CB_lags_stage3, sizeof(tables->stage3));
    SKP_memcpy(tables->offsets, SKP_Silk_cbk_offsets_stage3, sizeof(tables->offsets));
    SKP_memcpy(tables->sizes, SKP_Silk_cbk_sizes_stage3, sizeof(tables->sizes));
    SKP_memcpy(tables->ranges, SKP_Silk_Lag_range_stage3, sizeof(tables->ranges));
}

void silkr_oracle_pitch_analysis(silkr_pitch_result *out, const SKP_int16 *input,
                                 SKP_int rate_khz, SKP_int complexity, SKP_int threshold_q16,
                                 SKP_int threshold_q15, SKP_int for_ljc) {
    out->signal = SKP_Silk_pitch_analysis_core(input, out->pitch_out, &out->lag_index,
        &out->contour_index, &out->correlation_q15, out->previous_lag,
        threshold_q16, threshold_q15, rate_khz, complexity, for_ljc);
}

void silkr_oracle_find_pitch_lags(silkr_pitch_result *out, SKP_int16 *residual,
                                  const SKP_int16 *input, const silkr_pitch_settings *settings) {
    SKP_Silk_encoder_state_FIX encoder = {0};
    SKP_Silk_encoder_control_FIX control = {0};
    encoder.sCmn.fs_kHz = settings->rate_khz;
    encoder.sCmn.frame_length = FRAME_LENGTH_MS * settings->rate_khz;
    encoder.sCmn.la_pitch = LA_PITCH_MS * settings->rate_khz;
    encoder.sCmn.predictLPCOrder = settings->rate_khz == 8 ? MIN_LPC_ORDER : MAX_LPC_ORDER;
    encoder.sPred.pitch_LPC_win_length = FIND_PITCH_LPC_WIN_MS * settings->rate_khz;
    encoder.speech_activity_Q8 = settings->speech_activity_q8;
    encoder.sCmn.prev_sigtype = settings->previous_signal;
    encoder.sCmn.prevLag = out->previous_lag;
    encoder.LTPCorr_Q15 = out->correlation_q15;
    control.input_tilt_Q15 = settings->input_tilt_q15;
    SKP_Silk_setup_complexity(&encoder.sCmn, settings->complexity);

    SKP_Silk_find_pitch_lags_FIX(&encoder, &control, residual, input + encoder.sCmn.frame_length);
    out->signal = control.sCmn.sigtype;
    SKP_memcpy(out->pitch_out, control.sCmn.pitchL, sizeof(out->pitch_out));
    out->lag_index = control.sCmn.lagIndex;
    out->contour_index = control.sCmn.contourIndex;
    out->correlation_q15 = encoder.LTPCorr_Q15;
    out->previous_lag = encoder.sCmn.prevLag;
    out->prediction_gain_q16 = control.predGain_Q16;
}
