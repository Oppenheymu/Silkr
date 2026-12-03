#include <stdint.h>

#include "SKP_Silk_SigProc_FIX.h"

int32_t silkr_oracle_mul32(int32_t a, int32_t b) {
    return SKP_MUL(a, b);
}

uint32_t silkr_oracle_mul_u32(uint32_t a, uint32_t b) {
    return SKP_MUL_uint(a, b);
}

int32_t silkr_oracle_mla32(int32_t a, int32_t b, int32_t c) {
    return SKP_MLA(a, b, c);
}

int32_t silkr_oracle_smulwb(int32_t a, int32_t b) {
    return SKP_SMULWB(a, b);
}

int32_t silkr_oracle_smlawb(int32_t a, int32_t b, int32_t c) {
    return SKP_SMLAWB(a, b, c);
}

int32_t silkr_oracle_smulwt(int32_t a, int32_t b) {
    return SKP_SMULWT(a, b);
}

int32_t silkr_oracle_smlawt(int32_t a, int32_t b, int32_t c) {
    return SKP_SMLAWT(a, b, c);
}

int32_t silkr_oracle_smulbb(int32_t a, int32_t b) {
    return SKP_SMULBB(a, b);
}

int32_t silkr_oracle_smlabb(int32_t a, int32_t b, int32_t c) {
    return SKP_SMLABB(a, b, c);
}

int32_t silkr_oracle_smulbt(int32_t a, int32_t b) {
    return SKP_SMULBT(a, b);
}

int32_t silkr_oracle_smlabt(int32_t a, int32_t b, int32_t c) {
    return SKP_SMLABT(a, b, c);
}

int32_t silkr_oracle_smultt(int32_t a, int32_t b) {
    return SKP_SMULTT(a, b);
}

int32_t silkr_oracle_smlatt(int32_t a, int32_t b, int32_t c) {
    return SKP_SMLATT(a, b, c);
}

int64_t silkr_oracle_smull(int32_t a, int32_t b) {
    return SKP_SMULL(a, b);
}

int64_t silkr_oracle_smlal(int64_t a, int32_t b, int32_t c) {
    return SKP_SMLAL(a, b, c);
}

int64_t silkr_oracle_smlalbb(int64_t a, int16_t b, int16_t c) {
    return SKP_SMLALBB(a, b, c);
}

int32_t silkr_oracle_smulww(int32_t a, int32_t b) {
    return SKP_SMULWW(a, b);
}

int32_t silkr_oracle_smlaww(int32_t a, int32_t b, int32_t c) {
    return SKP_SMLAWW(a, b, c);
}

int32_t silkr_oracle_smmul(int32_t a, int32_t b) {
    return SKP_SMMUL(a, b);
}

int32_t silkr_oracle_nshift_mul_32_32(int32_t a, int32_t b) {
    return SKP_NSHIFT_MUL_32_32(a, b);
}

int32_t silkr_oracle_lshift32(int32_t a, uint32_t shift) {
    return SKP_LSHIFT32(a, shift & 31U);
}

int64_t silkr_oracle_lshift64(int64_t a, uint32_t shift) {
    return SKP_LSHIFT64(a, shift & 63U);
}

uint32_t silkr_oracle_lshift_u32(uint32_t a, uint32_t shift) {
    return SKP_LSHIFT_uint(a, shift & 31U);
}

int32_t silkr_oracle_lshift_sat32(int32_t a, uint32_t shift) {
    return SKP_LSHIFT_SAT32(a, shift & 31U);
}

int32_t silkr_oracle_rshift32(int32_t a, uint32_t shift) {
    return SKP_RSHIFT32(a, shift & 31U);
}

int64_t silkr_oracle_rshift64(int64_t a, uint32_t shift) {
    return SKP_RSHIFT64(a, shift & 63U);
}

uint32_t silkr_oracle_rshift_u32(uint32_t a, uint32_t shift) {
    return SKP_RSHIFT_uint(a, shift & 31U);
}

int32_t silkr_oracle_rshift_round32(int32_t a, uint32_t shift) {
    return shift == 0 ? a : shift <= 32 ? SKP_RSHIFT_ROUND(a, shift) : 0;
}

int64_t silkr_oracle_rshift_round64(int64_t a, uint32_t shift) {
    return shift == 0 ? a : shift <= 64 ? SKP_RSHIFT_ROUND64(a, shift) : 0;
}

int32_t silkr_oracle_add_lshift32(int32_t a, int32_t b, uint32_t shift) {
    return SKP_ADD_LSHIFT32(a, b, shift & 31U);
}

int32_t silkr_oracle_add_rshift32(int32_t a, int32_t b, uint32_t shift) {
    return SKP_ADD_RSHIFT32(a, b, shift & 31U);
}

uint32_t silkr_oracle_add_rshift_u32(uint32_t a, uint32_t b, uint32_t shift) {
    return SKP_ADD_RSHIFT_uint(a, b, shift & 31U);
}

int32_t silkr_oracle_sub_lshift32(int32_t a, int32_t b, uint32_t shift) {
    return SKP_SUB_LSHIFT32(a, b, shift & 31U);
}

int32_t silkr_oracle_sub_rshift32(int32_t a, int32_t b, uint32_t shift) {
    return SKP_SUB_RSHIFT32(a, b, shift & 31U);
}

int32_t silkr_oracle_ror32(int32_t a, int32_t rotation) {
    return SKP_ROR32(a, rotation);
}

int32_t silkr_oracle_add32(int32_t a, int32_t b) {
    return SKP_ADD32(a, b);
}

int64_t silkr_oracle_add64(int64_t a, int64_t b) {
    return SKP_ADD64(a, b);
}

int32_t silkr_oracle_sub32(int32_t a, int32_t b) {
    return SKP_SUB32(a, b);
}

int32_t silkr_oracle_div32(int32_t a, int32_t b) {
    if (b == 0) {
        return 0;
    }
    return a == INT32_MIN && b == -1 ? INT32_MIN : SKP_DIV32(a, b);
}

int16_t silkr_oracle_sat16(int32_t a) {
    return (int16_t)SKP_SAT16(a);
}

int32_t silkr_oracle_sat32(int64_t a) {
    return (int32_t)SKP_SAT32(a);
}

int16_t silkr_oracle_add_sat16(int16_t a, int16_t b) {
    return SKP_ADD_SAT16(a, b);
}

int32_t silkr_oracle_add_sat32(int32_t a, int32_t b) {
    return SKP_ADD_SAT32(a, b);
}

int32_t silkr_oracle_sub_sat32(int32_t a, int32_t b) {
    return SKP_SUB_SAT32(a, b);
}

int32_t silkr_oracle_add_pos_sat32(int32_t a, int32_t b) {
    return SKP_ADD_POS_SAT32(a, b);
}

int32_t silkr_oracle_min32(int32_t a, int32_t b) {
    return SKP_min_32(a, b);
}

int32_t silkr_oracle_max32(int32_t a, int32_t b) {
    return SKP_max_32(a, b);
}

int16_t silkr_oracle_max16(int16_t a, int16_t b) {
    return SKP_max_16(a, b);
}

int32_t silkr_oracle_limit32(int32_t a, int32_t bound1, int32_t bound2) {
    return SKP_LIMIT_32(a, bound1, bound2);
}

int32_t silkr_oracle_abs32(int32_t a) {
    return SKP_abs_int32(a);
}

int32_t silkr_oracle_clz16(int16_t a) {
    return SKP_Silk_CLZ16(a);
}

int32_t silkr_oracle_clz32(int32_t a) {
    return SKP_Silk_CLZ32(a);
}

int32_t silkr_oracle_clz64(int64_t a) {
    return SKP_Silk_CLZ64(a);
}

int32_t silkr_oracle_rand32(int32_t seed) {
    return SKP_RAND(seed);
}

int32_t silkr_oracle_fix_const(double value, uint32_t fractional_bits) {
    if (fractional_bits > 62) {
        return 0;
    }
    double result = value * ((int64_t)1 << fractional_bits) + 0.5;
    if (!(result > (double)INT32_MIN - 1.0 && result < (double)INT32_MAX + 1.0)) {
        return 0;
    }
    return SKP_FIX_CONST(value, fractional_bits);
}

int32_t silkr_oracle_add32_ovflw(int32_t a, int32_t b) {
    return SKP_ADD32_ovflw(a, b);
}

int32_t silkr_oracle_sub32_ovflw(int32_t a, int32_t b) {
    return SKP_SUB32_ovflw(a, b);
}

int32_t silkr_oracle_mla_ovflw(int32_t a, int32_t b, int32_t c) {
    return SKP_MLA_ovflw(a, b, c);
}

int32_t silkr_oracle_smlabb_ovflw(int32_t a, int32_t b, int32_t c) {
    return SKP_SMLABB_ovflw(a, b, c);
}

int32_t silkr_oracle_smlatt_ovflw(int32_t a, int32_t b, int32_t c) {
    return SKP_SMLATT_ovflw(a, b, c);
}

int32_t silkr_oracle_smlawb_ovflw(int32_t a, int32_t b, int32_t c) {
    return SKP_SMLAWB_ovflw(a, b, c);
}

int32_t silkr_oracle_smlawt_ovflw(int32_t a, int32_t b, int32_t c) {
    return SKP_SMLAWT_ovflw(a, b, c);
}

int32_t silkr_oracle_div32_16(int32_t a, int32_t b) {
    if (b == 0) {
        return 0;
    }
    return a == INT32_MIN && b == -1 ? INT32_MIN : SKP_DIV32_16(a, b);
}

int32_t silkr_oracle_abs(int32_t a) {
    return SKP_abs(a);
}
