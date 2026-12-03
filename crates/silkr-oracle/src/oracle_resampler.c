#include <stdlib.h>

#include "SKP_Silk_resampler_private.h"

void *silkr_oracle_resampler_new(int input_rate, int output_rate) {
    if (input_rate < 8000 || input_rate > 192000 || output_rate < 8000 || output_rate > 192000) {
        return NULL;
    }
    SKP_Silk_resampler_state_struct *state = malloc(sizeof(*state));
    if (state != NULL && SKP_Silk_resampler_init(state, input_rate, output_rate) != 0) {
        free(state);
        return NULL;
    }
    return state;
}

void silkr_oracle_resampler_free(void *state) {
    free(state);
}

void silkr_oracle_resampler_clear(void *state) {
    SKP_Silk_resampler_clear(state);
}

static size_t core_output_len(const SKP_Silk_resampler_state_struct *state, int len) {
    if (state->resampler_function == SKP_Silk_resampler_private_copy) {
        return (size_t)len;
    }
    if (state->resampler_function == SKP_Silk_resampler_private_up2_HQ_wrapper) {
        return 2 * (size_t)len;
    }

    int down2 = state->resampler_function == SKP_Silk_resampler_private_down_FIR && state->input2x;
    int up2 = state->resampler_function == SKP_Silk_resampler_private_IIR_FIR && state->input2x;
    int batch = state->batchSize >> down2;
    int samples = len >> down2;
    int full_index = batch << (16 + up2);
    int tail_index = (samples % batch) << (16 + up2);
    int step = state->invRatio_Q16;
    return (size_t)(samples / batch) * ((full_index + step - 1) / step)
        + (tail_index + step - 1) / step;
}

int silkr_oracle_resampler_process(void *raw_state, const SKP_int16 *input, int len,
                                   SKP_int16 *output, size_t capacity, size_t *written) {
    SKP_Silk_resampler_state_struct *state = raw_state;
    size_t span = 0;
    if (state->nPreDownsamplers == 0 && state->nPostUpsamplers == 0) {
        span = core_output_len(state, len);
        if (span > capacity) {
            return -1;
        }
    } else {
        size_t offset = 0;
        for (int remaining = len; remaining > 0;) {
            int batch = SKP_min(remaining, state->batchSizePrePost);
            int stride = SKP_SMULWB(state->ratio_Q16, batch);
            size_t actual = core_output_len(state, batch >> state->nPreDownsamplers);
            if (state->nPostUpsamplers != 0) {
                size_t needed = (size_t)(stride >> state->nPostUpsamplers);
                /* Protect the SDK's stack buffer and reject reads of unwritten samples. */
                if (actual > RESAMPLER_MAX_BATCH_SIZE_IN || actual < needed) {
                    return -1;
                }
                actual = needed << state->nPostUpsamplers;
            }
            size_t extent = (size_t)stride > actual ? (size_t)stride : actual;
            if (extent > capacity - offset) {
                return -1;
            }
            if (offset + extent > span) {
                span = offset + extent;
            }
            offset += (size_t)stride;
            remaining -= batch;
        }
    }

    SKP_int16 unused_output;
    if (capacity == 0) {
        output = &unused_output;
    }
    if (len != 0 && SKP_Silk_resampler(state, output, input, len) != 0) {
        return -1;
    }
    *written = span;
    return 0;
}
