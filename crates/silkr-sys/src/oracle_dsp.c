#include "SKP_Silk_SigProc_FIX.h"

SKP_int silkr_oracle_sigm_q15(SKP_int input_q5) {
    /* The SDK negates negative inputs before clipping. Pass an equivalent
       clipped input when the magnitude cannot be represented. */
    return SKP_Silk_sigm_Q15(input_q5 == SKP_int32_MIN ? -6 * 32 : input_q5);
}

void silkr_oracle_sum_sqr_shift(
    SKP_int32 *energy, SKP_int *shift, const SKP_int16 *input, SKP_int len
) {
    /* The SDK peels a halfword based on alignment even for an empty slice. */
    if (len == 0) {
        *energy = 0;
        *shift = 0;
        return;
    }
    SKP_Silk_sum_sqr_shift(energy, shift, input, len);
}
