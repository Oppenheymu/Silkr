/* Differential bridge for the Skype SILK SDK's public decoder API. */
#include "SKP_Silk_SDK_API.h"
#include "oracle_decode_frame.h"

SKP_int silkr_oracle_sdk_decode(void *state, SKP_int rate, const SKP_uint8 *payload, SKP_int length,
                               SKP_int16 *pcm, SKP_int *written, SKP_int *metadata) {
    SKP_Silk_decoder_state *decoder = state;
    SKP_int termination;
    if (!silkr_oracle_check_frame(decoder, payload, length, &termination)) {
        return SILKR_ORACLE_INVALID_INPUT;
    }
    SKP_SILK_SDK_DecControlStruct control = {0};
    control.API_sampleRate = rate;
    SKP_int16 samples = MAX_API_FS_KHZ * FRAME_LENGTH_MS;
    SKP_int status = SKP_Silk_SDK_Decode(decoder, &control, length == 0, payload, length, pcm, &samples);
    *written = samples;
    metadata[0] = control.moreInternalDecoderFrames;
    metadata[1] = control.framesPerPacket;
    metadata[2] = control.inBandFECOffset;
    return status;
}

void silkr_oracle_sdk_toc(const SKP_uint8 *payload, SKP_int length, SKP_int *fields,
                          SKP_int *vad, SKP_int *signal) {
    SKP_Silk_TOC_struct toc = {0};
    SKP_Silk_SDK_get_TOC(payload, length, &toc);
    fields[0] = toc.corrupt;
    fields[1] = toc.framesInPacket;
    fields[2] = toc.fs_kHz;
    fields[3] = toc.inbandLBRR;
    SKP_memcpy(vad, toc.vadFlags, sizeof(toc.vadFlags));
    SKP_memcpy(signal, toc.sigtypeFlags, sizeof(toc.sigtypeFlags));
}

SKP_int silkr_oracle_sdk_lbrr(const SKP_uint8 *payload, SKP_int length, SKP_int delay,
                             SKP_uint8 *output) {
    SKP_int16 written = 0;
    SKP_Silk_SDK_search_for_LBRR(payload, length, delay, output, &written);
    return written;
}
