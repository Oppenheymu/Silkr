/* Checked reference calls into the vendored fixed-point LPC analysis. */

#include "SKP_Silk_solve_LS_FIX.c"

int silkr_oracle_solve_ldl(SKP_int32 *a, int size, const SKP_int32 *b, SKP_int32 *x) {
    SKP_int32 copy[MAX_MATRIX_SIZE * MAX_MATRIX_SIZE];
    SKP_int32 lower[MAX_MATRIX_SIZE * MAX_MATRIX_SIZE];
    inv_D_t inverse[MAX_MATRIX_SIZE];

    /* The SDK asserts on exhaustion and would read an unwritten last pivot. */
    inverse[size - 1].Q36_part = 0;
    SKP_memcpy(copy, a, (size_t)size * (size_t)size * sizeof(*a));
    SKP_Silk_LDL_factorize_FIX(copy, size, lower, inverse);
    if (inverse[size - 1].Q36_part == 0) {
        return 0;
    }
    SKP_Silk_solve_LDL_FIX(a, size, b, x);
    return 1;
}

/* Guard the undefined divisions in unconditioned inputs while retaining the
 * SDK algorithms and the original fixed-point arithmetic on valid operands. */
static SKP_int32 checked_divide_q(SKP_int32 a, SKP_int32 b, int q, int *valid) {
    if (b == 0 || a == SKP_int32_MIN || b == SKP_int32_MIN ||
        q - 29 - SKP_Silk_CLZ32(SKP_abs(a)) + SKP_Silk_CLZ32(SKP_abs(b)) >= 32) {
        *valid = 0;
        return 0;
    }
    return SKP_DIV32_varQ(a, b, q);
}

#define SKP_DIV32_varQ(a, b, q) checked_divide_q((a), (b), (q), valid)
#define SKP_Silk_schur64(...) silkr_oracle_schur64(__VA_ARGS__, int *valid)
#include "SKP_Silk_schur64.c"
#undef SKP_Silk_schur64
#define SKP_Silk_burg_modified(...) silkr_oracle_burg(__VA_ARGS__, int *valid)
#include "SKP_Silk_burg_modified.c"
#undef SKP_Silk_burg_modified
#undef SKP_DIV32_varQ

static SKP_int32 checked_divide(SKP_int32 a, SKP_int32 b, int *valid) {
    if (b == 0 || (a == SKP_int32_MIN && b == -1)) {
        *valid = 0;
        return 0;
    }
    return SKP_DIV32(a, b);
}

#undef SKP_DIV32
#define SKP_DIV32(a, b) checked_divide((a), (b), valid)
#define SKP_Silk_A2NLSF(...) silkr_oracle_a2nlsf(__VA_ARGS__, int *valid)
#include "SKP_Silk_A2NLSF.c"
#undef SKP_Silk_A2NLSF
#undef SKP_DIV32
