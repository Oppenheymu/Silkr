/* Differential bridge for the Skype SILK SDK 1.0.9 decoder. */
#include "SKP_Silk_main.h"
#include "SKP_Silk_PLC.h"
#include "oracle_decode_frame.h"

/* Pointer-free snapshot. Buffer sizes and native state types come from the SDK. */
typedef struct {
    SKP_int32 prev_inv_gain_Q16;
    SKP_int32 sLTP_Q16[2 * MAX_FRAME_LENGTH];
    SKP_int32 sLPC_Q14[MAX_FRAME_LENGTH / NB_SUBFR + MAX_LPC_ORDER];
    SKP_int32 exc_Q10[MAX_FRAME_LENGTH];
    SKP_int32 res_Q10[MAX_FRAME_LENGTH];
    SKP_int16 outBuf[2 * MAX_FRAME_LENGTH];
    SKP_int lagPrev;
    SKP_int LastGainIndex;
    SKP_int32 HPState[DEC_HP_ORDER];
    SKP_int fs_kHz;
    SKP_int prevNLSF_Q15[MAX_LPC_ORDER];
    SKP_int first_frame_after_reset;
    SKP_int vadFlag;
    SKP_int lossCnt;
    SKP_int prev_sigtype;
    SKP_Silk_PLC_struct sPLC;
    SKP_Silk_CNG_struct sCNG;
} DecoderSnapshot;

#define DECODER_FIELDS(F) \
    F(prev_inv_gain_Q16) F(sLTP_Q16) F(sLPC_Q14) F(exc_Q10) F(res_Q10) F(outBuf) \
    F(lagPrev) F(LastGainIndex) F(HPState) F(fs_kHz) F(prevNLSF_Q15) \
    F(first_frame_after_reset) F(vadFlag) F(lossCnt) F(prev_sigtype) F(sPLC) F(sCNG)

static void save(DecoderSnapshot *snapshot, const SKP_Silk_decoder_state *decoder) {
#define SAVE(field) SKP_memcpy(&snapshot->field, &decoder->field, sizeof(snapshot->field));
    DECODER_FIELDS(SAVE)
#undef SAVE
}

static SKP_int valid_rate(SKP_int rate) {
    return rate == 8 || rate == 12 || rate == 16 || rate == 24;
}

static SKP_int load(SKP_Silk_decoder_state *decoder, const DecoderSnapshot *snapshot) {
    if (!valid_rate(snapshot->fs_kHz)) {
        return 0;
    }
    SKP_memset(decoder, 0, sizeof(*decoder));
    SKP_Silk_decoder_set_fs(decoder, snapshot->fs_kHz);
#define LOAD(field) SKP_memcpy(&decoder->field, &snapshot->field, sizeof(snapshot->field));
    DECODER_FIELDS(LOAD)
#undef LOAD
    return 1;
}

void silkr_decoder_core_init(DecoderSnapshot *snapshot) {
    SKP_Silk_decoder_state decoder;
    SKP_Silk_init_decoder(&decoder);
    save(snapshot, &decoder);
}

SKP_int silkr_decoder_core_set_fs(DecoderSnapshot *snapshot, SKP_int rate,
                                  SKP_int *dimensions, SKP_int16 *hp_a, SKP_int16 *hp_b) {
    SKP_Silk_decoder_state decoder;
    if (!load(&decoder, snapshot) || !valid_rate(rate)) {
        return 0;
    }
    SKP_Silk_decoder_set_fs(&decoder, rate);
    dimensions[0] = decoder.frame_length;
    dimensions[1] = decoder.subfr_length;
    dimensions[2] = decoder.LPC_order;
    dimensions[3] = decoder.psNLSF_CB[0]->nStages;
    dimensions[4] = decoder.psNLSF_CB[1]->nStages;
    SKP_memcpy(hp_a, decoder.HP_A, DEC_HP_ORDER * sizeof(*hp_a));
    SKP_memcpy(hp_b, decoder.HP_B, (DEC_HP_ORDER + 1) * sizeof(*hp_b));
    save(snapshot, &decoder);
    return 1;
}

/* Reads a standalone SDK parameter frame for use as synthesis input. */
SKP_int silkr_decoder_core_parameters(DecoderSnapshot *snapshot, SKP_Silk_decoder_control *control,
                                      const SKP_uint8 *packet, SKP_int length, SKP_int *pulses) {
    SKP_Silk_decoder_state decoder;
    if (!load(&decoder, snapshot) || length < 4 || length > MAX_ARITHM_BYTES) {
        return 0;
    }
    SKP_Silk_range_dec_init(&decoder.sRC, packet, length);
    SKP_Silk_decode_parameters(&decoder, control, pulses, 1);
    if (decoder.sRC.error || decoder.FrameTermination != SKP_SILK_LAST_FRAME) {
        return 0;
    }
    save(snapshot, &decoder);
    return 1;
}

SKP_int silkr_oracle_valid_decode(const SKP_Silk_decoder_state *decoder,
                                 const SKP_Silk_decoder_control *control) {
    const SKP_int max_lag = decoder->frame_length - LTP_ORDER / 2;
    if (decoder->prev_inv_gain_Q16 <= 0 || (unsigned)control->QuantOffsetType > 1 ||
        (unsigned)control->sigtype > SIG_TYPE_UNVOICED) {
        return 0;
    }
    if (control->sigtype == SIG_TYPE_VOICED) {
        for (SKP_int k = 0; k < NB_SUBFR; ++k) {
            const SKP_int whiten = k == 0 || (k == NB_SUBFR / 2 && control->NLSFInterpCoef_Q2 < 4);
            const SKP_int limit = max_lag - (whiten ? decoder->LPC_order : 0);
            if (control->pitchL[k] < LTP_ORDER / 2 + 1 || control->pitchL[k] > limit) {
                return 0;
            }
        }
    } else if (decoder->lossCnt && decoder->prev_sigtype == SIG_TYPE_VOICED) {
        return decoder->lagPrev >= 0 && decoder->lagPrev <= max_lag - decoder->LPC_order;
    }
    return 1;
}

SKP_int silkr_oracle_valid_conceal(const SKP_Silk_decoder_state *decoder) {
    const SKP_int length = decoder->frame_length;
    const SKP_int pitch_q8 = decoder->sPLC.fs_kHz == decoder->fs_kHz
        ? decoder->sPLC.pitchL_Q8 : length / 2;
    const SKP_int lag = SKP_RSHIFT_ROUND(pitch_q8, 8);
    /* At the largest frame size a reset lag can read past sLTP_Q16. */
    return lag >= 0 && lag + LTP_ORDER / 2 <= length &&
        (length != MAX_FRAME_LENGTH || lag >= LTP_ORDER / 2);
}

enum { DECODE, PLC_UPDATE, PLC_CONCEAL, PLC_GLUE, CNG };

SKP_int silkr_decoder_core_run(DecoderSnapshot *snapshot, SKP_Silk_decoder_control *control,
                               SKP_int operation, const SKP_int *pulses, SKP_int16 *pcm, SKP_int length) {
    SKP_Silk_decoder_state decoder;
    if (!load(&decoder, snapshot) || length != decoder.frame_length || decoder.lossCnt < 0) {
        return 0;
    }
    switch (operation) {
    case DECODE:
        if (!silkr_oracle_valid_decode(&decoder, control)) {
            return 0;
        }
        SKP_Silk_decode_core(&decoder, control, pcm, pulses);
        break;
    case PLC_UPDATE:
        if (control->sigtype == SIG_TYPE_VOICED && !silkr_oracle_valid_decode(&decoder, control)) {
            return 0;
        }
        SKP_Silk_PLC(&decoder, control, pcm, 0);
        break;
    case PLC_CONCEAL:
        if (!silkr_oracle_valid_conceal(&decoder)) {
            return 0;
        }
        SKP_Silk_PLC(&decoder, control, pcm, 1);
        break;
    case PLC_GLUE:
        if (decoder.sPLC.conc_energy < 0 || (unsigned)decoder.sPLC.conc_energy_shift >= 32) {
            return 0;
        }
        SKP_Silk_PLC_glue_frames(&decoder, pcm, length);
        break;
    case CNG:
        if (decoder.lossCnt && decoder.fs_kHz == decoder.sCNG.fs_kHz) {
            for (SKP_int i = 0; i < decoder.LPC_order; ++i) {
                if ((unsigned)decoder.sCNG.CNG_smth_NLSF_Q15[i] > SKP_int16_MAX) {
                    return 0;
                }
            }
        }
        SKP_Silk_CNG(&decoder, control, pcm, length);
        break;
    default:
        return 0;
    }
    save(snapshot, &decoder);
    return 1;
}

void silkr_decoder_core_lbrr_reset(SKP_SILK_LBRR_struct *slots) {
    SKP_Silk_encoder_state encoder;
    SKP_memcpy(encoder.LBRR_buffer, slots, sizeof(encoder.LBRR_buffer));
    SKP_Silk_LBRR_reset(&encoder);
    SKP_memcpy(slots, encoder.LBRR_buffer, sizeof(encoder.LBRR_buffer));
}

SKP_int32 silkr_decoder_core_inverse(SKP_int32 denominator, SKP_int q) {
    return SKP_INVERSE32_varQ(denominator, q);
}

SKP_int32 silkr_decoder_core_divide(SKP_int32 numerator, SKP_int32 denominator, SKP_int q) {
    return SKP_DIV32_varQ(numerator, denominator, q);
}

SKP_int32 silkr_decoder_core_sqrt(SKP_int32 input) {
    return SKP_Silk_SQRT_APPROX(input);
}
