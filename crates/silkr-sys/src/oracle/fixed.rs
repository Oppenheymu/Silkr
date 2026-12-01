//! Fixed-point reference calls backed by the original SDK macros.

macro_rules! sdk_functions {
    ($(fn $name:ident($($arg:ident: $ty:ty),*) -> $ret:ty;)*) => {
        mod ffi {
            unsafe extern "C" {
                $(
                    #[link_name = concat!("silkr_oracle_", stringify!($name))]
                    pub(super) fn $name($($arg: $ty),*) -> $ret;
                )*
            }
        }

        $(
            pub fn $name($($arg: $ty),*) -> $ret {
                // SAFETY: These wrappers take only scalars, and the C bridge
                // guards inputs that would make shifts, division, or casts undefined.
                unsafe { ffi::$name($($arg),*) }
            }
        )*
    };
}

sdk_functions! {
    fn mul32(a: i32, b: i32) -> i32;
    fn mul_u32(a: u32, b: u32) -> u32;
    fn mla32(a: i32, b: i32, c: i32) -> i32;
    fn smulwb(a: i32, b: i32) -> i32;
    fn smlawb(a: i32, b: i32, c: i32) -> i32;
    fn smulwt(a: i32, b: i32) -> i32;
    fn smlawt(a: i32, b: i32, c: i32) -> i32;
    fn smulbb(a: i32, b: i32) -> i32;
    fn smlabb(a: i32, b: i32, c: i32) -> i32;
    fn smulbt(a: i32, b: i32) -> i32;
    fn smlabt(a: i32, b: i32, c: i32) -> i32;
    fn smultt(a: i32, b: i32) -> i32;
    fn smlatt(a: i32, b: i32, c: i32) -> i32;
    fn smull(a: i32, b: i32) -> i64;
    fn smlal(a: i64, b: i32, c: i32) -> i64;
    fn smlalbb(a: i64, b: i16, c: i16) -> i64;
    fn smulww(a: i32, b: i32) -> i32;
    fn smlaww(a: i32, b: i32, c: i32) -> i32;
    fn smmul(a: i32, b: i32) -> i32;
    fn nshift_mul_32_32(a: i32, b: i32) -> i32;
    fn lshift32(a: i32, shift: u32) -> i32;
    fn lshift64(a: i64, shift: u32) -> i64;
    fn lshift_u32(a: u32, shift: u32) -> u32;
    fn lshift_sat32(a: i32, shift: u32) -> i32;
    fn rshift32(a: i32, shift: u32) -> i32;
    fn rshift64(a: i64, shift: u32) -> i64;
    fn rshift_u32(a: u32, shift: u32) -> u32;
    fn rshift_round32(a: i32, shift: u32) -> i32;
    fn rshift_round64(a: i64, shift: u32) -> i64;
    fn add_lshift32(a: i32, b: i32, shift: u32) -> i32;
    fn add_rshift32(a: i32, b: i32, shift: u32) -> i32;
    fn add_rshift_u32(a: u32, b: u32, shift: u32) -> u32;
    fn sub_lshift32(a: i32, b: i32, shift: u32) -> i32;
    fn sub_rshift32(a: i32, b: i32, shift: u32) -> i32;
    fn ror32(a: i32, rotation: i32) -> i32;
    fn add32(a: i32, b: i32) -> i32;
    fn add64(a: i64, b: i64) -> i64;
    fn sub32(a: i32, b: i32) -> i32;
    fn div32(a: i32, b: i32) -> i32;
    fn sat16(a: i32) -> i16;
    fn sat32(a: i64) -> i32;
    fn add_sat16(a: i16, b: i16) -> i16;
    fn add_sat32(a: i32, b: i32) -> i32;
    fn sub_sat32(a: i32, b: i32) -> i32;
    fn add_pos_sat32(a: i32, b: i32) -> i32;
    fn min32(a: i32, b: i32) -> i32;
    fn max32(a: i32, b: i32) -> i32;
    fn max16(a: i16, b: i16) -> i16;
    fn limit32(a: i32, bound1: i32, bound2: i32) -> i32;
    fn abs32(a: i32) -> i32;
    fn clz16(a: i16) -> i32;
    fn clz32(a: i32) -> i32;
    fn clz64(a: i64) -> i32;
    fn rand32(seed: i32) -> i32;
    fn fix_const(value: f64, fractional_bits: u32) -> i32;
    fn add32_ovflw(a: i32, b: i32) -> i32;
    fn sub32_ovflw(a: i32, b: i32) -> i32;
    fn mla_ovflw(a: i32, b: i32, c: i32) -> i32;
    fn smlabb_ovflw(a: i32, b: i32, c: i32) -> i32;
    fn smlatt_ovflw(a: i32, b: i32, c: i32) -> i32;
    fn smlawb_ovflw(a: i32, b: i32, c: i32) -> i32;
    fn smlawt_ovflw(a: i32, b: i32, c: i32) -> i32;
    fn div32_16(a: i32, b: i32) -> i32;
    fn abs(a: i32) -> i32;
}
