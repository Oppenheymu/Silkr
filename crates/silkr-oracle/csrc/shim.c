#include <stdlib.h>

#include "SKP_Silk_SDK_API.h"
#include "SKP_Silk_main_FIX.h"

enum {
    SILKR_OUT_OF_MEMORY = -100,
    SILKR_MAX_PACKET_BYTES = 1024
};

_Static_assert(SILKR_MAX_PACKET_BYTES == MAX_ARITHM_BYTES, "packet size");

typedef struct {
    SKP_Silk_encoder_state_FIX state;
    SKP_SILK_SDK_EncControlStruct control;
} SilkrEncoder;

int silkr_encoder_create(void **result, int rate, int internal_rate, int packet_samples,
                         int bit_rate, int loss, int complexity, int fec, int dtx) {
    SilkrEncoder *encoder = calloc(1, sizeof(*encoder));
    if (encoder == NULL) {
        return SILKR_OUT_OF_MEMORY;
    }
    int status = SKP_Silk_SDK_InitEncoder(&encoder->state, &encoder->control);
    if (status != 0) {
        free(encoder);
        return status;
    }
    encoder->control.API_sampleRate = rate;
    encoder->control.maxInternalSampleRate = internal_rate;
    encoder->control.packetSize = packet_samples;
    encoder->control.bitRate = bit_rate;
    encoder->control.packetLossPercentage = loss;
    encoder->control.complexity = complexity;
    encoder->control.useInBandFEC = fec;
    encoder->control.useDTX = dtx;
    *result = encoder;
    return 0;
}

int silkr_encoder_packet(void *state, const SKP_int16 *pcm, SKP_uint8 *output, int *written) {
    SilkrEncoder *encoder = state;
    SKP_int16 length = SILKR_MAX_PACKET_BYTES;
    int status = SKP_Silk_SDK_Encode(&encoder->state, &encoder->control, pcm,
                                    encoder->control.packetSize, output, &length);
    *written = length;
    return status;
}

int silkr_decoder_create(void **result) {
    SKP_Silk_decoder_state *decoder = calloc(1, sizeof(*decoder));
    if (decoder == NULL) {
        return SILKR_OUT_OF_MEMORY;
    }
    int status = SKP_Silk_SDK_InitDecoder(decoder);
    if (status != 0) {
        free(decoder);
        return status;
    }
    *result = decoder;
    return 0;
}

void silkr_state_free(void *state) {
    free(state);
}
