/* Differential bridge for SKP_Silk_decode_frame. */
#include "oracle_decode_frame.h"

SKP_int silkr_oracle_check_frame(const SKP_Silk_decoder_state *decoder, const SKP_uint8 *payload,
                                SKP_int length, SKP_int *termination) {
    *termination = SKP_SILK_LAST_FRAME;
    if (length == 0) {
        return !decoder->moreInternalDecoderFrames && silkr_oracle_valid_conceal(decoder);
    }
    if (length < 4 || length > MAX_ARITHM_BYTES) {
        return 0;
    }
    SKP_Silk_decoder_state probe = *decoder;
    if (!probe.moreInternalDecoderFrames) {
        probe.nFramesDecoded = 0;
        SKP_Silk_range_dec_init(&probe.sRC, payload, length);
    }
    SKP_Silk_decoder_control control = {0};
    SKP_int pulses[MAX_FRAME_LENGTH];
    SKP_Silk_decode_parameters(&probe, &control, pulses, 0);
    *termination = probe.FrameTermination;
    return !probe.sRC.error && silkr_oracle_valid_decode(&probe, &control);
}

SKP_int silkr_oracle_decode_frame(void *state, const SKP_uint8 *payload, SKP_int length,
                                 SKP_int16 *pcm, SKP_int *written) {
    SKP_Silk_decoder_state *decoder = state;
    SKP_int termination;
    if (!silkr_oracle_check_frame(decoder, payload, length, &termination) ||
        termination == SKP_SILK_MORE_FRAMES) {
        return SILKR_ORACLE_INVALID_INPUT;
    }
    SKP_int16 samples = 0;
    SKP_int used = 0;
    decoder->nFramesDecoded = 0;
    SKP_int status = SKP_Silk_decode_frame(decoder, pcm, &samples, payload, length, length == 0, &used);
    *written = samples;
    return status;
}
