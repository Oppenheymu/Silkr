/* Differential test bridge for the SDK's noise shaping quantizers. */

#include "SKP_Silk_main.h"
#include <stddef.h>

typedef struct {
    SKP_int signal;
    SKP_int seed;
    SKP_int quant_offset;
    SKP_int nlsf_interp_q2;
    SKP_int pitch_lags[NB_SUBFR];
    SKP_int prediction_order;
    SKP_int shaping_order;
    SKP_int16 prediction_q12[2][MAX_LPC_ORDER];
    SKP_int16 ltp_q14[NB_SUBFR * LTP_ORDER];
    SKP_int16 ar_q13[NB_SUBFR * MAX_SHAPE_LPC_ORDER];
    SKP_int32 harmonic_gain_q14[NB_SUBFR];
    SKP_int32 tilt_q14[NB_SUBFR];
    SKP_int32 lf_shaping_q14[NB_SUBFR];
    SKP_int32 gains_q16[NB_SUBFR];
    SKP_int lambda_q10;
    SKP_int ltp_scale_q14;
} silkr_nsq_control;

_Static_assert(NB_SUBFR == 4 && MAX_FRAME_LENGTH == 480, "NSQ frame layout");
_Static_assert(LTP_ORDER == 5 && NSQ_LPC_BUF_LENGTH == 32, "NSQ prediction history layout");
_Static_assert(MAX_LPC_ORDER == 16 && MAX_SHAPE_LPC_ORDER == 16, "NSQ coefficients layout");
_Static_assert(sizeof(SKP_int) == 4 && sizeof(SKP_int32) == 4 && sizeof(SKP_int16) == 2,
               "NSQ field widths");
_Static_assert(offsetof(silkr_nsq_control, prediction_q12) % 4 == 0, "NSQ LPC alignment");

static SKP_int run_nsq(SKP_Silk_nsq_state *state, const silkr_nsq_control *input,
                       const SKP_int16 *weighted, SKP_int8 *pulses, SKP_int frame,
                       SKP_int paths, SKP_int warping_q16)
{
    SKP_Silk_encoder_state encoder = {0};
    SKP_Silk_encoder_control control = {0};

    encoder.frame_length = frame;
    encoder.subfr_length = frame / NB_SUBFR;
    encoder.predictLPCOrder = input->prediction_order;
    encoder.shapingLPCOrder = input->shaping_order;
    control.sigtype = input->signal;
    control.Seed = input->seed;
    control.QuantOffsetType = input->quant_offset;
    SKP_memcpy(control.pitchL, input->pitch_lags, sizeof(control.pitchL));

    if (paths == 0) {
        SKP_Silk_NSQ(&encoder, &control, state, weighted, pulses, input->nlsf_interp_q2,
                     input->prediction_q12, input->ltp_q14, input->ar_q13,
                     input->harmonic_gain_q14, input->tilt_q14, input->lf_shaping_q14,
                     input->gains_q16, input->lambda_q10, input->ltp_scale_q14);
    } else {
        encoder.nStatesDelayedDecision = paths;
        encoder.warping_Q16 = warping_q16;
        SKP_Silk_NSQ_del_dec(&encoder, &control, state, weighted, pulses, input->nlsf_interp_q2,
                             input->prediction_q12, input->ltp_q14, input->ar_q13,
                             input->harmonic_gain_q14, input->tilt_q14, input->lf_shaping_q14,
                             input->gains_q16, input->lambda_q10, input->ltp_scale_q14);
    }
    return control.Seed;
}

void silkr_oracle_nsq_run(SKP_Silk_nsq_state *state, const silkr_nsq_control *input,
                          const SKP_int16 *weighted, SKP_int8 *pulses, SKP_int frame)
{
    run_nsq(state, input, weighted, pulses, frame, 0, 0);
}

SKP_int silkr_oracle_nsq_del_dec(SKP_Silk_nsq_state *state, const silkr_nsq_control *input,
                               const SKP_int16 *weighted, SKP_int8 *pulses, SKP_int frame,
                               SKP_int paths, SKP_int warping_q16)
{
    return run_nsq(state, input, weighted, pulses, frame, paths, warping_q16);
}
