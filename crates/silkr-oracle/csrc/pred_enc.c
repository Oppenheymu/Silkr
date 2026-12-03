/* Reference calls into the vendored encoder prediction and gain stages. */

#include "SKP_Silk_main_FIX.h"
#include "SKP_Silk_setup_complexity.h"

typedef struct {
    SKP_int rate_khz;
    SKP_int complexity;
    SKP_int packet_size_ms;
    SKP_int packet_loss;
    SKP_int frames_in_packet;
    SKP_int first_frame;
} silkr_pred_settings;

typedef struct {
    SKP_int32 gains_q16[NB_SUBFR];
    SKP_int signal;
    SKP_int pitch_lags[NB_SUBFR];
    SKP_int speech_activity_q8;
    SKP_int sparseness_q8;
    SKP_int current_snr_q7;
    SKP_int input_tilt_q15;
    SKP_int input_quality_q14;
    SKP_int coding_quality_q14;
    SKP_int quant_offset;
} silkr_pred_input;

typedef struct {
    SKP_int previous_nlsf_q15[MAX_LPC_ORDER];
    SKP_int previous_coding_gain_q7;
    SKP_int high_pass_gain_q7;
} silkr_pred_history;

typedef struct {
    SKP_int16 ltp_q14[NB_SUBFR][LTP_ORDER];
    SKP_int16 lpc_q12[2][MAX_LPC_ORDER];
    SKP_int coding_gain_q7;
    SKP_int periodicity_index;
    SKP_int ltp_indices[NB_SUBFR];
    SKP_int scale_index;
    SKP_int scale_q14;
    SKP_int nlsf_indices[NLSF_MSVQ_MAX_CB_STAGES];
    SKP_int interpolation_q2;
    SKP_int32 energies[NB_SUBFR];
    SKP_int energy_q[NB_SUBFR];
} silkr_pred_result;

typedef struct {
    SKP_int32 gains_q16[NB_SUBFR];
    SKP_int gain_indices[NB_SUBFR];
    SKP_int quant_offset;
    SKP_int lambda_q10;
} silkr_gain_result;

static SKP_int configure(SKP_Silk_encoder_state_FIX *enc, const silkr_pred_settings *settings,
                          SKP_int bitrate) {
    SKP_int status = SKP_Silk_init_encoder_FIX(enc);
    if (status != 0) {
        return status;
    }
    enc->sCmn.API_fs_Hz = settings->rate_khz * 1000;
    enc->sCmn.maxInternal_fs_kHz = settings->rate_khz;
    status = SKP_Silk_control_encoder_FIX(enc, settings->packet_size_ms, bitrate,
        settings->packet_loss, 0, settings->complexity);
    if (status != 0 || enc->sCmn.fs_kHz != settings->rate_khz) {
        return -1;
    }
    enc->sCmn.nFramesInPayloadBuf = settings->frames_in_packet;
    enc->sCmn.first_frame_after_reset = settings->first_frame;
    return 0;
}

SKP_int silkr_oracle_pred_prepare(silkr_pred_input *out, SKP_int16 *residual, const SKP_int16 *pcm,
                                  const silkr_pred_settings *settings, SKP_int bitrate) {
    SKP_Silk_encoder_state_FIX enc = {0};
    SKP_Silk_encoder_control_FIX ctrl = {0};
    SKP_int vad_snr_q7;
    SKP_int status = configure(&enc, settings, bitrate);
    if (status != 0) {
        return status;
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
    SKP_Silk_noise_shape_analysis_FIX(&enc, &ctrl, residual + enc.sCmn.frame_length, frame);
    SKP_memcpy(out->gains_q16, ctrl.Gains_Q16, sizeof(out->gains_q16));
    SKP_memcpy(out->pitch_lags, ctrl.sCmn.pitchL, sizeof(out->pitch_lags));
    out->signal = ctrl.sCmn.sigtype;
    out->speech_activity_q8 = enc.speech_activity_Q8;
    out->sparseness_q8 = ctrl.sparseness_Q8;
    out->current_snr_q7 = ctrl.current_SNR_dB_Q7;
    out->input_tilt_q15 = ctrl.input_tilt_Q15;
    out->input_quality_q14 = ctrl.input_quality_Q14;
    out->coding_quality_q14 = ctrl.coding_quality_Q14;
    out->quant_offset = ctrl.sCmn.QuantOffsetType;
    return 0;
}

SKP_int silkr_oracle_find_pred_coefs(silkr_pred_result *out, silkr_pred_history *history,
                                    const silkr_pred_settings *settings, SKP_int bitrate,
                                    const silkr_pred_input *input, const SKP_int16 *pcm,
                                    const SKP_int16 *residual) {
    SKP_Silk_encoder_state_FIX enc = {0};
    SKP_Silk_encoder_control_FIX ctrl = {0};
    SKP_int status = configure(&enc, settings, bitrate);
    if (status != 0) {
        return status;
    }
    SKP_memcpy(enc.x_buf, pcm, 2 * enc.sCmn.frame_length * sizeof(SKP_int16));
    SKP_memcpy(enc.sPred.prev_NLSFq_Q15, history->previous_nlsf_q15, sizeof(history->previous_nlsf_q15));
    enc.prevLTPredCodGain_Q7 = history->previous_coding_gain_q7;
    enc.HPLTPredCodGain_Q7 = history->high_pass_gain_q7;
    enc.speech_activity_Q8 = input->speech_activity_q8;
    ctrl.sparseness_Q8 = input->sparseness_q8;
    ctrl.sCmn.sigtype = input->signal;
    SKP_memcpy(ctrl.sCmn.pitchL, input->pitch_lags, sizeof(input->pitch_lags));
    SKP_memcpy(ctrl.Gains_Q16, input->gains_q16, sizeof(input->gains_q16));

    SKP_Silk_find_pred_coefs_FIX(&enc, &ctrl, residual);

    SKP_memcpy(out->ltp_q14, ctrl.LTPCoef_Q14, sizeof(out->ltp_q14));
    SKP_memcpy(out->lpc_q12, ctrl.PredCoef_Q12, sizeof(out->lpc_q12));
    out->coding_gain_q7 = ctrl.LTPredCodGain_Q7;
    out->periodicity_index = ctrl.sCmn.PERIndex;
    SKP_memcpy(out->ltp_indices, ctrl.sCmn.LTPIndex, sizeof(out->ltp_indices));
    out->scale_index = ctrl.sCmn.LTP_scaleIndex;
    out->scale_q14 = ctrl.LTP_scale_Q14;
    SKP_memcpy(out->nlsf_indices, ctrl.sCmn.NLSFIndices, sizeof(out->nlsf_indices));
    out->interpolation_q2 = ctrl.sCmn.NLSFInterpCoef_Q2;
    SKP_memcpy(out->energies, ctrl.ResNrg, sizeof(out->energies));
    SKP_memcpy(out->energy_q, ctrl.ResNrgQ, sizeof(out->energy_q));
    SKP_memcpy(history->previous_nlsf_q15, enc.sPred.prev_NLSFq_Q15, sizeof(history->previous_nlsf_q15));
    history->previous_coding_gain_q7 = enc.prevLTPredCodGain_Q7;
    history->high_pass_gain_q7 = enc.HPLTPredCodGain_Q7;
    return 0;
}

void silkr_oracle_process_gains(silkr_gain_result *out, SKP_int *previous_index,
                               const silkr_pred_settings *settings, const silkr_pred_input *input,
                               const silkr_pred_result *prediction) {
    SKP_Silk_encoder_state_FIX enc = {0};
    SKP_Silk_encoder_control_FIX ctrl = {0};
    enc.sCmn.fs_kHz = settings->rate_khz;
    enc.sCmn.subfr_length = FRAME_LENGTH_MS * settings->rate_khz / NB_SUBFR;
    SKP_Silk_setup_complexity(&enc.sCmn, settings->complexity);
    enc.sCmn.nFramesInPayloadBuf = settings->frames_in_packet;
    enc.sShape.LastGainIndex = *previous_index;
    enc.speech_activity_Q8 = input->speech_activity_q8;
    ctrl.sCmn.sigtype = input->signal;
    ctrl.sCmn.QuantOffsetType = input->quant_offset;
    ctrl.current_SNR_dB_Q7 = input->current_snr_q7;
    ctrl.input_tilt_Q15 = input->input_tilt_q15;
    ctrl.input_quality_Q14 = input->input_quality_q14;
    ctrl.coding_quality_Q14 = input->coding_quality_q14;
    ctrl.LTPredCodGain_Q7 = prediction->coding_gain_q7;
    SKP_memcpy(ctrl.ResNrg, prediction->energies, sizeof(prediction->energies));
    SKP_memcpy(ctrl.ResNrgQ, prediction->energy_q, sizeof(prediction->energy_q));
    SKP_memcpy(ctrl.Gains_Q16, input->gains_q16, sizeof(input->gains_q16));

    SKP_Silk_process_gains_FIX(&enc, &ctrl);

    *previous_index = enc.sShape.LastGainIndex;
    SKP_memcpy(out->gains_q16, ctrl.Gains_Q16, sizeof(out->gains_q16));
    SKP_memcpy(out->gain_indices, ctrl.sCmn.GainsIndices, sizeof(out->gain_indices));
    out->quant_offset = ctrl.sCmn.QuantOffsetType;
    out->lambda_q10 = ctrl.Lambda_Q10;
}

void silkr_oracle_find_ltp(SKP_int16 *taps, SKP_int32 *matrices, SKP_int *coding_gain,
                           SKP_int *shifts, const SKP_int16 *residual, const SKP_int *lags,
                           const SKP_int32 *weights, SKP_int subframe) {
    SKP_int frame = NB_SUBFR * subframe;
    SKP_Silk_find_LTP_FIX(taps, matrices, coding_gain, residual, residual + frame / 2,
        lags, weights, subframe, frame, shifts);
}

void silkr_oracle_ltp_filter(SKP_int16 *out, const SKP_int16 *pcm, const SKP_int16 *taps,
                             const SKP_int *lags, const SKP_int32 *inverse_gains,
                             SKP_int subframe, SKP_int order) {
    SKP_Silk_LTP_analysis_filter_FIX(out, pcm + NB_SUBFR * subframe - order, taps,
        lags, inverse_gains, subframe, order);
}

void silkr_oracle_ltp_scale(SKP_int *index, SKP_int *scale, SKP_int *previous_gain,
                            SKP_int *high_pass_gain, SKP_int coding_gain, SKP_int loss,
                            SKP_int packet_ms, SKP_int conditional) {
    SKP_Silk_encoder_state_FIX enc = {0};
    SKP_Silk_encoder_control_FIX ctrl = {0};
    enc.sCmn.PacketSize_ms = packet_ms;
    enc.sCmn.PacketLoss_perc = loss;
    enc.sCmn.nFramesInPayloadBuf = conditional;
    enc.prevLTPredCodGain_Q7 = *previous_gain;
    enc.HPLTPredCodGain_Q7 = *high_pass_gain;
    ctrl.LTPredCodGain_Q7 = coding_gain;
    SKP_Silk_LTP_scale_ctrl_FIX(&enc, &ctrl);
    *previous_gain = enc.prevLTPredCodGain_Q7;
    *high_pass_gain = enc.HPLTPredCodGain_Q7;
    *index = ctrl.sCmn.LTP_scaleIndex;
    *scale = ctrl.LTP_scale_Q14;
}

void silkr_oracle_lpc_energy(SKP_int32 *energy, SKP_int *q, const SKP_int16 *input,
                             const SKP_int16 *coefficients, const SKP_int32 *gains,
                             SKP_int subframe, SKP_int order) {
    SKP_int16 taps[2][MAX_LPC_ORDER] = {0};
    SKP_memcpy(taps[0], coefficients, order * sizeof(SKP_int16));
    SKP_memcpy(taps[1], coefficients + order, order * sizeof(SKP_int16));
    SKP_Silk_residual_energy_FIX(energy, q, input, taps, gains, subframe, order);
}
