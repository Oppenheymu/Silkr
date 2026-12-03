#include "SKP_Silk_main_FIX.h"
#include "SKP_Silk_SDK_API.h"

static int finish(SKP_Silk_range_coder_state *rc, SKP_uint8 *output) {
    if (rc->error) {
        return rc->error;
    }
    int bytes;
    SKP_Silk_range_coder_get_length(rc, &bytes);
    if (bytes > MAX_ARITHM_BYTES) {
        return RANGE_CODER_WRITE_BEYOND_BUFFER;
    }
    SKP_Silk_range_enc_wrap_up(rc);
    SKP_memcpy(output, rc->buffer, bytes);
    return bytes;
}

static const SKP_uint16 range_models[][4] = {
    {0, 1, 65534, 65535},
    {0, 7000, 24000, 65535},
    {0, 32767, 32768, 65535},
};

int silkr_entropy_range_encode(const SKP_uint8 *models, const SKP_uint8 *symbols,
                               int count, int capacity, SKP_uint8 *output, int *bits) {
    SKP_Silk_range_coder_state rc = {0};
    SKP_Silk_range_enc_init(&rc);
    rc.bufferLength = capacity;
    for (int i = 0; i < count; i++) {
        SKP_Silk_range_encoder(&rc, symbols[i], range_models[models[i]]);
        if (rc.error) {
            return rc.error;
        }
        int bytes;
        bits[i] = SKP_Silk_range_coder_get_length(&rc, &bytes);
    }
    int bytes;
    SKP_Silk_range_coder_get_length(&rc, &bytes);
    if (bytes > capacity) {
        return RANGE_CODER_WRITE_BEYOND_BUFFER;
    }
    return finish(&rc, output);
}

int silkr_entropy_range_decode(const SKP_uint8 *models, int count, const SKP_uint8 *payload,
                               int length, int *symbols, int *bits) {
    SKP_Silk_range_coder_state rc = {0};
    SKP_Silk_range_dec_init(&rc, payload, length);
    if (rc.error) {
        return rc.error;
    }
    for (int i = 0; i < count; i++) {
        SKP_Silk_range_decoder(&symbols[i], &rc, range_models[models[i]], 1 + (i & 1));
        if (rc.error) {
            return rc.error;
        }
        int bytes;
        bits[i] = SKP_Silk_range_coder_get_length(&rc, &bytes);
    }
    SKP_Silk_range_coder_check_after_decoding(&rc);
    return rc.error;
}

int silkr_entropy_shell(const int *input, int *decoded, SKP_uint8 *output) {
    int sums[SHELL_CODEC_FRAME_LENGTH];
    SKP_memcpy(sums, input, sizeof(sums));
    for (int i = 0; i < SHELL_CODEC_FRAME_LENGTH; i++) {
        if (sums[i] < 0 || sums[i] > MAX_PULSES) {
            return RANGE_CODER_CDF_OUT_OF_RANGE;
        }
    }
    for (int level = 0, n = SHELL_CODEC_FRAME_LENGTH / 2; n > 0; level++, n /= 2) {
        for (int i = 0; i < n; i++) {
            sums[i] = sums[2 * i] + sums[2 * i + 1];
            if (sums[i] > SKP_Silk_max_pulses_table[level]) {
                return RANGE_CODER_CDF_OUT_OF_RANGE;
            }
        }
    }
    SKP_Silk_range_coder_state rc = {0};
    SKP_Silk_range_enc_init(&rc);
    SKP_Silk_shell_encoder(&rc, input);
    int length = finish(&rc, output);
    if (length > 0) {
        SKP_Silk_range_dec_init(&rc, output, length);
        SKP_Silk_shell_decoder(decoded, &rc, sums[0]);
        if (rc.error) {
            return rc.error;
        }
    }
    return length;
}

int silkr_entropy_signs(const SKP_int8 *input, int count, int signal, int offset, int rate,
                        int *decoded, SKP_uint8 *output) {
    SKP_Silk_range_coder_state rc = {0};
    SKP_Silk_range_enc_init(&rc);
    SKP_Silk_encode_signs(&rc, input, count, signal, offset, rate);
    int length = finish(&rc, output);
    if (length > 0) {
        for (int i = 0; i < count; i++) {
            decoded[i] = SKP_abs((int)input[i]);
        }
        SKP_Silk_range_dec_init(&rc, output, length);
        SKP_Silk_decode_signs(&rc, decoded, count, signal, offset, rate);
        if (rc.error) {
            return rc.error;
        }
    }
    return length;
}

int silkr_entropy_pulses_encode(const SKP_int8 *pulses, int count, int signal, int offset,
                                SKP_uint8 *output) {
    SKP_Silk_range_coder_state rc = {0};
    SKP_Silk_range_enc_init(&rc);
    SKP_Silk_encode_pulses(&rc, signal, offset, pulses, count);
    return finish(&rc, output);
}

int silkr_entropy_pulses_decode(const SKP_uint8 *payload, int length, int count, int signal,
                                int offset, int *pulses, int *rate) {
    SKP_Silk_range_coder_state rc = {0};
    SKP_Silk_range_dec_init(&rc, payload, length);
    if (rc.error) {
        return rc.error;
    }
    SKP_Silk_decoder_control ctrl = {0};
    ctrl.sigtype = signal;
    ctrl.QuantOffsetType = offset;
    SKP_Silk_decode_pulses(&rc, &ctrl, pulses, count);
    if (rc.error == 0) {
        SKP_Silk_range_coder_check_after_decoding(&rc);
    }
    *rate = ctrl.RateLevelIndex;
    return rc.error;
}

typedef struct {
    int signal;
    int offset;
    int gains[NB_SUBFR];
    int nlsf[NLSF_MSVQ_MAX_CB_STAGES];
    int interp;
    int lag;
    int contour;
    int periodicity;
    int ltp[NB_SUBFR];
    int scale;
    int seed;
    int vad;
    int termination;
} EncodeFrame;

static int in_range(int index, int count) {
    return index >= 0 && index < count;
}

static int load_control(SKP_Silk_encoder_control *ctrl, const SKP_Silk_encoder_state *enc,
                        const EncodeFrame *frame) {
    if (!in_range(frame->signal, 2) || !in_range(frame->offset, 2) ||
        !in_range(frame->interp, 5) || !in_range(frame->seed, 4) || !in_range(frame->vad, 2)) {
        return 0;
    }
    ctrl->sigtype = frame->signal;
    ctrl->QuantOffsetType = frame->offset;
    ctrl->NLSFInterpCoef_Q2 = frame->interp;
    ctrl->Seed = frame->seed;
    for (int i = 0; i < NB_SUBFR; i++) {
        int count = (i == 0 && enc->nFramesInPayloadBuf == 0) ? N_LEVELS_QGAIN :
            MAX_DELTA_GAIN_QUANT - MIN_DELTA_GAIN_QUANT + 1;
        if (!in_range(frame->gains[i], count)) {
            return 0;
        }
        ctrl->GainsIndices[i] = frame->gains[i];
    }
    const SKP_Silk_NLSF_CB_struct *book = enc->psNLSF_CB[frame->signal];
    for (int i = 0; i < book->nStages; i++) {
        if (!in_range(frame->nlsf[i], book->CBStages[i].nVectors)) {
            return 0;
        }
        ctrl->NLSFIndices[i] = frame->nlsf[i];
    }
    if (frame->signal == SIG_TYPE_VOICED) {
        if (!in_range(frame->lag, 16 * enc->fs_kHz + 1) ||
            !in_range(frame->contour, enc->fs_kHz == 8 ? 11 : 34) ||
            !in_range(frame->periodicity, NB_LTP_CBKS) || !in_range(frame->scale, 3)) {
            return 0;
        }
        ctrl->lagIndex = frame->lag;
        ctrl->contourIndex = frame->contour;
        ctrl->PERIndex = frame->periodicity;
        ctrl->LTP_scaleIndex = frame->scale;
        for (int i = 0; i < NB_SUBFR; i++) {
            if (!in_range(frame->ltp[i], SKP_Silk_LTP_vq_sizes[frame->periodicity])) {
                return 0;
            }
            ctrl->LTPIndex[i] = frame->ltp[i];
        }
    }
    return 1;
}

int silkr_entropy_parameters_encode(int rate, const EncodeFrame *frames, int count,
                                     const SKP_int8 *pulses, SKP_uint8 *output) {
    SKP_Silk_encoder_state enc = {0};
    SKP_Silk_range_coder_state rc = {0};
    SKP_Silk_range_enc_init(&rc);
    enc.fs_kHz = rate;
    enc.frame_length = rate * FRAME_LENGTH_MS;
    enc.useInterpolatedNLSFs = 1;
    enc.psNLSF_CB[0] = rate == 8 ? &SKP_Silk_NLSF_CB0_10 : &SKP_Silk_NLSF_CB0_16;
    enc.psNLSF_CB[1] = rate == 8 ? &SKP_Silk_NLSF_CB1_10 : &SKP_Silk_NLSF_CB1_16;
    for (int i = 0; i < count; i++) {
        SKP_Silk_encoder_control ctrl = {0};
        if (!load_control(&ctrl, &enc, &frames[i]) || !in_range(frames[i].termination, 4)) {
            return RANGE_CODER_CDF_OUT_OF_RANGE;
        }
        enc.vadFlag = frames[i].vad;
        SKP_Silk_encode_parameters(&enc, &ctrl, &rc, pulses + i * enc.frame_length);
        SKP_Silk_range_encoder(&rc, frames[i].termination, SKP_Silk_FrameTermination_CDF);
        enc.nFramesInPayloadBuf++;
    }
    return finish(&rc, output);
}

typedef struct {
    int rate;
    int signal;
    int offset;
    int interp;
    int periodicity;
    SKP_int16 ltp_q14[NB_SUBFR][LTP_ORDER];
    int ltp_scale_q14;
    int seed;
    int vad;
    int rate_level;
    int termination;
    int bytes_left;
    int pulses[MAX_FRAME_LENGTH];
} DecodeFrame;

int silkr_entropy_parameters_decode(const SKP_uint8 *payload, int length,
                                     DecodeFrame *frames, int *decoded) {
    SKP_Silk_decoder_state dec = {0};
    SKP_Silk_range_dec_init(&dec.sRC, payload, length);
    *decoded = 0;
    while (dec.sRC.error == 0 && *decoded < MAX_FRAMES_PER_PACKET) {
        SKP_Silk_decoder_control ctrl = {0};
        DecodeFrame *frame = &frames[*decoded];
        SKP_Silk_decode_parameters(&dec, &ctrl, frame->pulses, 0);
        if (dec.sRC.error) {
            break;
        }
        frame->rate = dec.fs_kHz;
        frame->signal = ctrl.sigtype;
        frame->offset = ctrl.QuantOffsetType;
        frame->interp = ctrl.NLSFInterpCoef_Q2;
        frame->periodicity = ctrl.PERIndex;
        SKP_memcpy(frame->ltp_q14, ctrl.LTPCoef_Q14, sizeof(frame->ltp_q14));
        frame->ltp_scale_q14 = ctrl.LTP_scale_Q14;
        frame->seed = ctrl.Seed;
        frame->vad = dec.vadFlag;
        frame->rate_level = ctrl.RateLevelIndex;
        frame->termination = dec.FrameTermination;
        frame->bytes_left = dec.nBytesLeft;
        dec.first_frame_after_reset = 0;
        dec.nFramesDecoded++;
        (*decoded)++;
        if (dec.FrameTermination != SKP_SILK_MORE_FRAMES) {
            break;
        }
    }
    return dec.sRC.error;
}

int silkr_entropy_encode_pcm(int rate, const SKP_int16 *pcm, int samples, SKP_uint8 *output) {
    SKP_Silk_encoder_state_FIX enc;
    SKP_SILK_SDK_EncControlStruct ctrl = {0};
    int status = SKP_Silk_SDK_InitEncoder(&enc, &ctrl);
    if (status != 0) {
        return status;
    }
    ctrl.API_sampleRate = rate * 1000;
    ctrl.maxInternalSampleRate = ctrl.API_sampleRate;
    ctrl.packetSize = samples;
    ctrl.bitRate = 36000;
    ctrl.complexity = 2;
    SKP_int16 length = MAX_ARITHM_BYTES;
    status = SKP_Silk_SDK_Encode(&enc, &ctrl, pcm, samples, output, &length);
    return status == 0 ? length : status;
}
