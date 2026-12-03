/* Reference calls for noise shaping analysis and prefiltering. */

#include "SKP_Silk_main_FIX.h"
#include "SKP_Silk_setup_complexity.h"

typedef struct {
    SKP_int rate_khz;
    SKP_int complexity;
} silkr_shaping_settings;

typedef struct {
    SKP_int snr_db_q7;
    SKP_int buffered_ms;
    SKP_int fec_snr_comp_q8;
    SKP_int speech_activity_q8;
    SKP_int ltp_correlation_q15;
    SKP_int prediction_gain_q16;
    SKP_int quality_q15[VAD_N_BANDS];
    SKP_int tilt_q15;
    SKP_int signal;
    SKP_int lags[NB_SUBFR];
} silkr_shaping_input;

typedef struct {
    SKP_int lookahead;
    SKP_int window;
    SKP_int order;
    SKP_int warping_q16;
} silkr_shaping_layout;

typedef struct {
    SKP_int32 average_gain_q16;
    SKP_int32 harmonic_boost_q16;
    SKP_int32 harmonic_shape_gain_q16;
    SKP_int32 tilt_q16;
} silkr_shaping_history;

typedef struct {
    SKP_int16 ltp[LTP_BUF_LENGTH];
    SKP_int32 ar_q14[MAX_SHAPE_LPC_ORDER + 1];
    SKP_int ltp_index;
    SKP_int32 lf_ar_q12;
    SKP_int32 lf_ma_q12;
    SKP_int harmonic_hp;
    SKP_int previous_lag;
} silkr_prefilter_history;

typedef struct {
    SKP_int32 gains_q16[NB_SUBFR];
    SKP_int pre_gains_q14[NB_SUBFR];
    SKP_int16 analysis_ar_q13[NB_SUBFR][MAX_SHAPE_LPC_ORDER];
    SKP_int16 synthesis_ar_q13[NB_SUBFR][MAX_SHAPE_LPC_ORDER];
    SKP_int32 lf_shaping_q14[NB_SUBFR];
    SKP_int harmonic_boost_q14[NB_SUBFR];
    SKP_int harmonic_shape_gain_q14[NB_SUBFR];
    SKP_int tilt_q14[NB_SUBFR];
    SKP_int current_snr_db_q7;
    SKP_int input_quality_q14;
    SKP_int coding_quality_q14;
    SKP_int sparseness_q8;
    SKP_int quant_offset;
} silkr_shaping_result;

SKP_int silkr_oracle_shaping_prepare(silkr_shaping_input *out, silkr_shaping_layout *layout,
                                   SKP_int16 *residual, const SKP_int16 *pcm,
                                   const silkr_shaping_settings *settings, SKP_int bitrate) {
    SKP_Silk_encoder_state_FIX enc = {0};
    SKP_Silk_encoder_control_FIX ctrl = {0};
    SKP_int vad_snr_q7;
    SKP_int status = SKP_Silk_init_encoder_FIX(&enc);
    if (status != 0) {
        return status;
    }
    enc.sCmn.API_fs_Hz = settings->rate_khz * 1000;
    enc.sCmn.maxInternal_fs_kHz = settings->rate_khz;
    status = SKP_Silk_control_encoder_FIX(&enc, FRAME_LENGTH_MS, bitrate, 0, 0, settings->complexity);
    if (status != 0 || enc.sCmn.fs_kHz != settings->rate_khz) {
        return -1;
    }
    SKP_memcpy(enc.x_buf, pcm, (2 * enc.sCmn.frame_length + LA_SHAPE_MS * settings->rate_khz)
        * sizeof(SKP_int16));
    const SKP_int16 *frame = enc.x_buf + enc.sCmn.frame_length;
    status = SKP_Silk_VAD_GetSA_Q8(&enc.sCmn.sVAD, &enc.speech_activity_Q8, &vad_snr_q7,
        ctrl.input_quality_bands_Q15, &ctrl.input_tilt_Q15, frame, enc.sCmn.frame_length);
    if (status != 0) {
        return status;
    }
    SKP_Silk_find_pitch_lags_FIX(&enc, &ctrl, residual, frame);

    out->snr_db_q7 = enc.SNR_dB_Q7;
    out->buffered_ms = enc.BufferedInChannel_ms;
    out->fec_snr_comp_q8 = enc.inBandFEC_SNR_comp_Q8;
    out->speech_activity_q8 = enc.speech_activity_Q8;
    out->ltp_correlation_q15 = enc.LTPCorr_Q15;
    out->prediction_gain_q16 = ctrl.predGain_Q16;
    SKP_memcpy(out->quality_q15, ctrl.input_quality_bands_Q15, sizeof(out->quality_q15));
    out->tilt_q15 = ctrl.input_tilt_Q15;
    out->signal = ctrl.sCmn.sigtype;
    SKP_memcpy(out->lags, ctrl.sCmn.pitchL, sizeof(out->lags));

    layout->lookahead = enc.sCmn.la_shape;
    layout->window = enc.sCmn.shapeWinLength;
    layout->order = enc.sCmn.shapingLPCOrder;
    layout->warping_q16 = enc.sCmn.warping_Q16;
    return 0;
}

void silkr_oracle_shaping_run(silkr_shaping_result *out, SKP_int16 *weighted,
                             silkr_shaping_history *history, silkr_prefilter_history *prefilter,
                             const silkr_shaping_settings *settings, const silkr_shaping_input *input,
                             const SKP_int16 *pcm, const SKP_int16 *residual) {
    SKP_Silk_encoder_state_FIX enc = {0};
    SKP_Silk_encoder_control_FIX ctrl = {0};
    enc.sCmn.fs_kHz = settings->rate_khz;
    enc.sCmn.frame_length = FRAME_LENGTH_MS * settings->rate_khz;
    enc.sCmn.subfr_length = enc.sCmn.frame_length / NB_SUBFR;
    SKP_Silk_setup_complexity(&enc.sCmn, settings->complexity);

    enc.SNR_dB_Q7 = input->snr_db_q7;
    enc.BufferedInChannel_ms = input->buffered_ms;
    enc.inBandFEC_SNR_comp_Q8 = input->fec_snr_comp_q8;
    enc.speech_activity_Q8 = input->speech_activity_q8;
    enc.LTPCorr_Q15 = input->ltp_correlation_q15;
    ctrl.predGain_Q16 = input->prediction_gain_q16;
    SKP_memcpy(ctrl.input_quality_bands_Q15, input->quality_q15, sizeof(input->quality_q15));
    ctrl.input_tilt_Q15 = input->tilt_q15;
    ctrl.sCmn.sigtype = input->signal;
    SKP_memcpy(ctrl.sCmn.pitchL, input->lags, sizeof(input->lags));

    enc.avgGain_Q16 = history->average_gain_q16;
    enc.sShape.HarmBoost_smth_Q16 = history->harmonic_boost_q16;
    enc.sShape.HarmShapeGain_smth_Q16 = history->harmonic_shape_gain_q16;
    enc.sShape.Tilt_smth_Q16 = history->tilt_q16;
    SKP_memcpy(enc.sPrefilt.sLTP_shp, prefilter->ltp, sizeof(prefilter->ltp));
    SKP_memcpy(enc.sPrefilt.sAR_shp, prefilter->ar_q14, sizeof(prefilter->ar_q14));
    enc.sPrefilt.sLTP_shp_buf_idx = prefilter->ltp_index;
    enc.sPrefilt.sLF_AR_shp_Q12 = prefilter->lf_ar_q12;
    enc.sPrefilt.sLF_MA_shp_Q12 = prefilter->lf_ma_q12;
    enc.sPrefilt.sHarmHP = prefilter->harmonic_hp;
    enc.sPrefilt.lagPrev = prefilter->previous_lag;

    const SKP_int16 *frame = pcm + enc.sCmn.la_shape;
    SKP_Silk_noise_shape_analysis_FIX(&enc, &ctrl, residual, frame);
    SKP_Silk_prefilter_FIX(&enc, &ctrl, weighted, frame);

    SKP_memcpy(out->gains_q16, ctrl.Gains_Q16, sizeof(out->gains_q16));
    SKP_memcpy(out->pre_gains_q14, ctrl.GainsPre_Q14, sizeof(out->pre_gains_q14));
    SKP_memcpy(out->analysis_ar_q13, ctrl.AR1_Q13, sizeof(out->analysis_ar_q13));
    SKP_memcpy(out->synthesis_ar_q13, ctrl.AR2_Q13, sizeof(out->synthesis_ar_q13));
    SKP_memcpy(out->lf_shaping_q14, ctrl.LF_shp_Q14, sizeof(out->lf_shaping_q14));
    SKP_memcpy(out->harmonic_boost_q14, ctrl.HarmBoost_Q14, sizeof(out->harmonic_boost_q14));
    SKP_memcpy(out->harmonic_shape_gain_q14, ctrl.HarmShapeGain_Q14, sizeof(out->harmonic_shape_gain_q14));
    SKP_memcpy(out->tilt_q14, ctrl.Tilt_Q14, sizeof(out->tilt_q14));
    out->current_snr_db_q7 = ctrl.current_SNR_dB_Q7;
    out->input_quality_q14 = ctrl.input_quality_Q14;
    out->coding_quality_q14 = ctrl.coding_quality_Q14;
    out->sparseness_q8 = ctrl.sparseness_Q8;
    out->quant_offset = ctrl.sCmn.QuantOffsetType;

    history->average_gain_q16 = enc.avgGain_Q16;
    history->harmonic_boost_q16 = enc.sShape.HarmBoost_smth_Q16;
    history->harmonic_shape_gain_q16 = enc.sShape.HarmShapeGain_smth_Q16;
    history->tilt_q16 = enc.sShape.Tilt_smth_Q16;
    SKP_memcpy(prefilter->ltp, enc.sPrefilt.sLTP_shp, sizeof(prefilter->ltp));
    SKP_memcpy(prefilter->ar_q14, enc.sPrefilt.sAR_shp, sizeof(prefilter->ar_q14));
    prefilter->ltp_index = enc.sPrefilt.sLTP_shp_buf_idx;
    prefilter->lf_ar_q12 = enc.sPrefilt.sLF_AR_shp_Q12;
    prefilter->lf_ma_q12 = enc.sPrefilt.sLF_MA_shp_Q12;
    prefilter->harmonic_hp = enc.sPrefilt.sHarmHP;
    prefilter->previous_lag = enc.sPrefilt.lagPrev;
}
