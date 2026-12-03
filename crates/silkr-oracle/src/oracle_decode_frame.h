#ifndef SILKR_ORACLE_DECODE_FRAME_H
#define SILKR_ORACLE_DECODE_FRAME_H

#include "SKP_Silk_main.h"

enum { SILKR_ORACLE_INVALID_INPUT = -200 };

SKP_int silkr_oracle_valid_decode(const SKP_Silk_decoder_state *decoder,
                                 const SKP_Silk_decoder_control *control);
SKP_int silkr_oracle_valid_conceal(const SKP_Silk_decoder_state *decoder);
SKP_int silkr_oracle_check_frame(const SKP_Silk_decoder_state *decoder, const SKP_uint8 *payload,
                                SKP_int length, SKP_int *termination);

#endif
