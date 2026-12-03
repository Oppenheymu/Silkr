#include "SKP_Silk_SDK_API.h"
#include "SKP_Silk_main_FIX.h"

/* Encode a continuous stream with the public SDK and fixed-size output slots. */
int silkr_oracle_encode_stream(const SKP_SILK_SDK_EncControlStruct *settings,
                              const SKP_int16 *pcm, int packets, SKP_uint8 *output,
                              SKP_int16 *lengths) {
    SKP_Silk_encoder_state_FIX state;
    SKP_SILK_SDK_EncControlStruct control;
    int status = SKP_Silk_SDK_InitEncoder(&state, &control);
    if (status != 0) {
        return status;
    }
    for (int i = 0; i < packets; i++) {
        SKP_int16 length = MAX_ARITHM_BYTES;
        status = SKP_Silk_SDK_Encode(&state, &settings[i], pcm, settings[i].packetSize,
                                     output, &length);
        if (status != 0) {
            return status;
        }
        lengths[i] = length;
        pcm += settings[i].packetSize;
        output += MAX_ARITHM_BYTES;
    }
    return 0;
}
