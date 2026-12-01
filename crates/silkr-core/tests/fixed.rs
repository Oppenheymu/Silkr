use std::num::NonZeroI32;

use silkr_core::fixed;
use silkr_sys::oracle::fixed as sdk;

const WORDS: [i32; 21] = [
    i32::MIN,
    i32::MIN + 1,
    -65_537,
    -65_536,
    -65_535,
    -32_769,
    -32_768,
    -32_767,
    -3,
    -2,
    -1,
    0,
    1,
    2,
    3,
    32_767,
    32_768,
    65_535,
    65_536,
    i32::MAX - 1,
    i32::MAX,
];

const DOUBLE_WORDS: [i64; 9] = [
    i64::MIN,
    i64::MIN + 1,
    i32::MIN as i64,
    -1,
    0,
    1,
    i32::MAX as i64,
    i64::MAX - 1,
    i64::MAX,
];

macro_rules! compare {
    ($args:tt; $($name:ident),+ $(,)?) => {
        $(
            compare!(@one $name $args);
        )+
    };
    (@one $name:ident ($($arg:expr),+)) => {
        assert_eq!(
            fixed::$name($($arg),+),
            sdk::$name($($arg),+),
            "{} with {:?}",
            stringify!($name),
            ($($arg,)+)
        )
    };
}

#[test]
fn word_arithmetic_matches_sdk_at_boundaries() {
    for a in WORDS {
        compare!((a); abs32, clz32, rand32, sat16);
        assert_eq!(fixed::abs32(a), sdk::abs(a));

        for b in WORDS {
            compare!((a, b); add32, sub32, add_sat32, sub_sat32, add_pos_sat32, min32, max32);
            compare!((a, b); mul32, smulwb, smulwt, smulbb, smulbt, smultt, smull, smulww, smmul, nshift_mul_32_32);
            compare!((a as u32, b as u32); mul_u32);
            assert_eq!(fixed::add32(a, b), sdk::add32_ovflw(a, b));
            assert_eq!(fixed::sub32(a, b), sdk::sub32_ovflw(a, b));

            if let Some(divisor) = NonZeroI32::new(b) {
                let result = fixed::div32(a, divisor);
                assert_eq!(result, sdk::div32(a, b));
                assert_eq!(result, sdk::div32_16(a, b));
            }

            for c in WORDS {
                compare!((a, b, c); limit32, mla32, smlawb, smlawt, smlabb, smlabt, smlatt, smlaww);
                assert_eq!(fixed::mla32(a, b, c), sdk::mla_ovflw(a, b, c));
                assert_eq!(fixed::smlawb(a, b, c), sdk::smlawb_ovflw(a, b, c));
                assert_eq!(fixed::smlawt(a, b, c), sdk::smlawt_ovflw(a, b, c));
                assert_eq!(fixed::smlabb(a, b, c), sdk::smlabb_ovflw(a, b, c));
                assert_eq!(fixed::smlatt(a, b, c), sdk::smlatt_ovflw(a, b, c));
            }

            for accumulator in DOUBLE_WORDS {
                compare!((accumulator, a, b); smlal);
                compare!((accumulator, a as i16, b as i16); smlalbb);
            }
        }
    }
}

#[test]
fn halfword_and_double_word_arithmetic_match_sdk() {
    for a in i16::MIN..=i16::MAX {
        compare!((a); clz16);
        for b in [i16::MIN, -1, 0, 1, i16::MAX] {
            compare!((a, b); add_sat16, max16);
        }
    }

    for a in DOUBLE_WORDS {
        compare!((a); clz64, sat32);
        for b in DOUBLE_WORDS {
            compare!((a, b); add64);
        }
    }
}

#[test]
fn shifts_match_sdk_for_every_defined_shift_count() {
    for a in WORDS {
        for shift in 0..32 {
            compare!((a, shift); lshift32, rshift32, lshift_sat32);
            compare!((a as u32, shift); lshift_u32, rshift_u32);

            for b in WORDS {
                compare!((a, b, shift); add_lshift32, add_rshift32, sub_lshift32, sub_rshift32);
                compare!((a as u32, b as u32, shift); add_rshift_u32);
            }
        }
        for shift in 1..=32 {
            compare!((a, shift); rshift_round32);
            let half = 1_i32 << (shift - 1);
            compare!((half, shift); rshift_round32);
            compare!((half.wrapping_neg(), shift); rshift_round32);
        }
        for rotation in (-64..=64).chain([i32::MIN, i32::MAX]) {
            compare!((a, rotation); ror32);
        }
        assert_eq!(fixed::rshift_round32(a, 0), a);
        assert_eq!(fixed::rshift_round32(a, 33), 0);
    }

    for a in DOUBLE_WORDS {
        for shift in 0..64 {
            compare!((a, shift); lshift64, rshift64);
        }
        for shift in 1..=64 {
            compare!((a, shift); rshift_round64);
            let half = 1_i64 << (shift - 1);
            compare!((half, shift); rshift_round64);
            compare!((half.wrapping_neg(), shift); rshift_round64);
        }
        assert_eq!(fixed::rshift_round64(a, 0), a);
        assert_eq!(fixed::rshift_round64(a, 65), 0);
    }
}

#[test]
fn constant_conversion_matches_sdk_rounding() {
    for fractional_bits in 0..=62 {
        let unit = 1.0 / ((1_u64 << fractional_bits) as f64);
        for value in [-2_147_483_648.5, -1.5, -0.5, 0.0, 0.5, 1.5, 2_147_483_646.5] {
            compare!((value * unit, fractional_bits); fix_const);
        }
    }
    compare!((0.6, 15); fix_const);
    compare!((0.00001, 32); fix_const);
}

#[test]
fn multiply_accumulates_match_sdk_for_deterministic_full_word_inputs() {
    let mut state = 0xa715_902b_u32;
    let mut word = || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        state as i32
    };
    for _ in 0..16_384 {
        let (a, b, c) = (word(), word(), word());
        compare!((a, b, c); mla32, smlawb, smlawt, smlabb, smlabt, smlatt, smlaww);
        compare!((a, b); smull, smulww, smmul, add_sat32, sub_sat32);
    }
}
