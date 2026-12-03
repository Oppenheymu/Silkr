#include "SKP_Silk_main_FIX.h"
#include "SKP_Silk_tuning_parameters.h"

typedef struct {
    SKP_int activity_q8;
    SKP_int snr_db_q7;
    SKP_int quality_q15[VAD_N_BANDS];
    SKP_int tilt_q15;
} SilkrVadOutput;

typedef struct {
    SKP_int32 smooth_q15[2];
    SKP_int32 delay[2];
} SilkrHpState;

typedef struct {
    SKP_int rate_khz;
    SKP_int api_rate_hz;
    SKP_int max_rate_khz;
    SKP_int32 target_bps;
    SKP_int packet_size_ms;
    SKP_int voice_active;
    SKP_int wideband;
} SilkrBandwidthSettings;

typedef struct {
    SKP_int32 bitrate_diff;
    SKP_Silk_LP_state lp;
} SilkrBandwidthState;

void silkr_oracle_vad_init(SKP_Silk_VAD_state *state) {
    SKP_Silk_VAD_Init(state);
}

void silkr_oracle_vad(SKP_Silk_VAD_state *state, SilkrVadOutput *out,
                      const SKP_int16 *input, SKP_int len) {
    SKP_Silk_VAD_GetSA_Q8(state, &out->activity_q8, &out->snr_db_q7,
                         out->quality_q15, &out->tilt_q15, input, len);
}

void silkr_oracle_hp_init(SilkrHpState *state) {
    SKP_Silk_encoder_state_FIX enc;
    SKP_Silk_init_encoder_FIX(&enc);
    state->smooth_q15[0] = enc.variable_HP_smth1_Q15;
    state->smooth_q15[1] = enc.variable_HP_smth2_Q15;
    SKP_memcpy(state->delay, enc.sCmn.In_HP_State, sizeof(state->delay));
}

SKP_int silkr_oracle_hp(SilkrHpState *state, SKP_int16 *out,
                       const SKP_int16 *input, SKP_int rate_khz, SKP_int lag,
                       SKP_int activity_q8, SKP_int quality_q15) {
    SKP_Silk_encoder_state_FIX enc = {0};
    SKP_Silk_encoder_control_FIX ctrl = {0};
    enc.sCmn.fs_kHz = rate_khz;
    enc.sCmn.frame_length = FRAME_LENGTH_MS * rate_khz;
    enc.sCmn.prev_sigtype = lag > 0 ? SIG_TYPE_VOICED : SIG_TYPE_UNVOICED;
    enc.sCmn.prevLag = lag;
    enc.speech_activity_Q8 = activity_q8;
    enc.variable_HP_smth1_Q15 = state->smooth_q15[0];
    enc.variable_HP_smth2_Q15 = state->smooth_q15[1];
    SKP_memcpy(enc.sCmn.In_HP_State, state->delay, sizeof(state->delay));
    ctrl.input_quality_bands_Q15[0] = quality_q15;

    SKP_Silk_HP_variable_cutoff_FIX(&enc, &ctrl, out, input);

    state->smooth_q15[0] = enc.variable_HP_smth1_Q15;
    state->smooth_q15[1] = enc.variable_HP_smth2_Q15;
    SKP_memcpy(state->delay, enc.sCmn.In_HP_State, sizeof(state->delay));
    return ctrl.pitch_freq_low_Hz;
}

void silkr_oracle_swb(SKP_Silk_detect_SWB_state *state, const SKP_int16 *input, SKP_int len) {
    SKP_Silk_detect_SWB_input(state, input, len);
}

void silkr_oracle_record_activity(SKP_Silk_detect_SWB_state *state, SKP_int activity_q8) {
    if (activity_q8 > SKP_FIX_CONST(WB_DETECT_ACTIVE_SPEECH_LEVEL_THRES, 8)) {
        state->ActiveSpeech_ms = SKP_ADD_POS_SAT32(state->ActiveSpeech_ms, FRAME_LENGTH_MS);
    }
}

void silkr_oracle_lp(SilkrBandwidthState *state, SKP_int16 *out,
                     const SKP_int16 *input, SKP_int len) {
    SKP_Silk_LP_variable_cutoff(&state->lp, out, input, len);
}

void silkr_oracle_bw_rate_changed(SilkrBandwidthState *state) {
    /* Match LP bookkeeping in SDK codec setup when the caller commits a rate. */
    SKP_memset(state->lp.In_LP_State, 0, sizeof(state->lp.In_LP_State));
    state->lp.transition_frame_no = state->lp.mode == 1 ? 1 : 0;
}

SKP_int silkr_oracle_bw(SilkrBandwidthState *state, const SilkrBandwidthSettings *settings) {
    SKP_Silk_encoder_state enc = {0};
    SKP_int selected;

    enc.fs_kHz = settings->rate_khz;
    enc.API_fs_Hz = settings->api_rate_hz;
    enc.maxInternal_fs_kHz = settings->max_rate_khz;
    enc.PacketSize_ms = settings->packet_size_ms;
    enc.vadFlag = settings->voice_active ? VOICE_ACTIVITY : NO_VOICE_ACTIVITY;
    enc.sSWBdetect.WB_detected = settings->wideband;
    enc.bitrateDiff = state->bitrate_diff;
    enc.sLP = state->lp;
    switch (enc.fs_kHz) {
        case 24:
            enc.bitrate_threshold_down = SWB2WB_BITRATE_BPS;
            enc.bitrate_threshold_up = SKP_int32_MAX;
            break;
        case 16:
            enc.bitrate_threshold_down = WB2MB_BITRATE_BPS;
            enc.bitrate_threshold_up = WB2SWB_BITRATE_BPS;
            break;
        case 12:
            enc.bitrate_threshold_down = MB2NB_BITRATE_BPS;
            enc.bitrate_threshold_up = MB2WB_BITRATE_BPS;
            break;
        case 8:
            enc.bitrate_threshold_up = NB2MB_BITRATE_BPS;
            break;
    }

    selected = SKP_Silk_control_audio_bandwidth(&enc, settings->target_bps);

    state->bitrate_diff = enc.bitrateDiff;
    state->lp = enc.sLP;
    return selected;
}
