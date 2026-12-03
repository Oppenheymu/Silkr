//! LPC, NLSF, pitch, and gain reference calls into the original SDK.

const MAX_ORDER: usize = 16;
const SUBFRAMES: usize = 4;
const COSINE_TABLE_SIZE: usize = 129;

mod ffi {
    unsafe extern "C" {
        #[link_name = "silkr_oracle_lsf_cos_q12"]
        pub(super) fn cosine_table() -> *const i32;
        #[link_name = "silkr_oracle_decode_nlsf"]
        pub(super) fn decode_nlsf(
            output: *mut i32,
            indices: *const i32,
            count: usize,
            order: usize,
            book: usize,
        ) -> i32;
        #[link_name = "SKP_Silk_NLSF_stabilize"]
        pub(super) fn stabilize(input: *mut i32, delta: *const i32, order: i32);
        #[link_name = "silkr_oracle_nlsf_to_lpc"]
        pub(super) fn nlsf_to_lpc(output: *mut i16, input: *const i32, order: i32, stable: i32);
        #[link_name = "SKP_Silk_LPC_inverse_pred_gain"]
        pub(super) fn inverse_q12(gain: *mut i32, coefficients: *const i16, order: i32) -> i32;
        #[link_name = "SKP_Silk_LPC_inverse_pred_gain_Q24"]
        pub(super) fn inverse_q24(gain: *mut i32, coefficients: *const i32, order: i32) -> i32;
        #[link_name = "SKP_Silk_bwexpander"]
        pub(super) fn expand_q12(coefficients: *mut i16, order: i32, chirp: i32);
        #[link_name = "SKP_Silk_bwexpander_32"]
        pub(super) fn expand_i32(coefficients: *mut i32, order: i32, chirp: i32);
        #[link_name = "silkr_oracle_lpc_synthesis"]
        pub(super) fn synthesis(
            input: *const i16,
            coefficients: *const i16,
            gain: i32,
            state: *mut i32,
            output: *mut i16,
            len: i32,
            order: i32,
            specialized: i32,
        );
        #[link_name = "SKP_Silk_interpolate"]
        pub(super) fn interpolate(
            output: *mut i32,
            first: *const i32,
            second: *const i32,
            weight: i32,
            order: i32,
        );
        #[link_name = "silkr_oracle_decode_pitch"]
        pub(super) fn decode_pitch(lag: i32, contour: i32, output: *mut i32, rate: i32) -> i32;
        #[link_name = "SKP_Silk_gains_quant"]
        pub(super) fn quantize(
            indices: *mut i32,
            gains: *mut i32,
            previous: *mut i32,
            conditional: i32,
        );
        #[link_name = "SKP_Silk_gains_dequant"]
        pub(super) fn dequantize(
            gains: *mut i32,
            indices: *const i32,
            previous: *mut i32,
            conditional: i32,
        );
    }
}

pub fn cosine_table() -> &'static [i32; COSINE_TABLE_SIZE] {
    // SAFETY: The bridge returns the aligned, immutable SDK table of 129 words.
    unsafe { &*ffi::cosine_table().cast() }
}

pub fn decode_nlsf<const ORDER: usize>(indices: &[i32], book: usize) -> Option<[i32; ORDER]> {
    let mut output = [0; ORDER];
    // SAFETY: The bridge checks the order, codebook, count and indices before
    // calling the SDK. The pointers cover ORDER and indices.len() words.
    let valid = unsafe {
        ffi::decode_nlsf(
            output.as_mut_ptr(),
            indices.as_ptr(),
            indices.len(),
            ORDER,
            book,
        )
    };
    (valid != 0).then_some(output)
}

pub fn stabilize(input: &mut [i32], delta: &[i32]) {
    assert!((1..=MAX_ORDER).contains(&input.len()));
    assert_eq!(delta.len(), input.len() + 1);
    assert!(delta[input.len()] > 0);
    // SAFETY: Input and delta have the required lengths and the final gap is positive.
    unsafe { ffi::stabilize(input.as_mut_ptr(), delta.as_ptr(), input.len() as i32) }
}

pub fn nlsf_to_lpc<const ORDER: usize>(input: &[i32; ORDER], stable: bool) -> [i16; ORDER] {
    assert!((2..=MAX_ORDER).contains(&ORDER) && ORDER.is_multiple_of(2));
    assert!(input.iter().all(|&value| (0..1 << 15).contains(&value)));
    let mut output = [0; ORDER];
    // SAFETY: Both buffers have ORDER elements, the order fits the SDK workspace,
    // and each frequency indexes two valid cosine table entries.
    unsafe {
        ffi::nlsf_to_lpc(
            output.as_mut_ptr(),
            input.as_ptr(),
            ORDER as i32,
            i32::from(stable),
        )
    };
    output
}

pub fn inverse_pred_gain_q12(coefficients: &[i16]) -> Result<i32, i32> {
    assert!((1..=MAX_ORDER).contains(&coefficients.len()));
    let mut gain = 0;
    // SAFETY: The input fits the SDK's workspace, and gain holds one writable word.
    let unstable =
        unsafe { ffi::inverse_q12(&mut gain, coefficients.as_ptr(), coefficients.len() as i32) };
    if unstable == 0 { Ok(gain) } else { Err(gain) }
}

pub fn inverse_pred_gain_q24(coefficients: &[i32]) -> Result<i32, i32> {
    assert!((1..=MAX_ORDER).contains(&coefficients.len()));
    let mut gain = 0;
    // SAFETY: The input fits the SDK's workspace, and gain holds one writable word.
    let unstable =
        unsafe { ffi::inverse_q24(&mut gain, coefficients.as_ptr(), coefficients.len() as i32) };
    if unstable == 0 { Ok(gain) } else { Err(gain) }
}

pub fn expand_q12(coefficients: &mut [i16], chirp_q16: i32) {
    assert!((1..=MAX_ORDER).contains(&coefficients.len()));
    // SAFETY: The SDK accesses only the nonempty coefficient slice up to the given length.
    unsafe {
        ffi::expand_q12(
            coefficients.as_mut_ptr(),
            coefficients.len() as i32,
            chirp_q16,
        )
    };
}

pub fn expand_i32(coefficients: &mut [i32], chirp_q16: i32) {
    assert!((1..=MAX_ORDER).contains(&coefficients.len()));
    // SAFETY: The SDK accesses only the nonempty coefficient slice up to the given length.
    unsafe {
        ffi::expand_i32(
            coefficients.as_mut_ptr(),
            coefficients.len() as i32,
            chirp_q16,
        )
    };
}

pub fn synthesis<const ORDER: usize>(
    input: &[i16],
    coefficients: &[i16; ORDER],
    gain: i32,
    state: &mut [i32; ORDER],
    output: &mut [i16],
    specialized: bool,
) {
    assert!((2..=MAX_ORDER).contains(&ORDER) && ORDER.is_multiple_of(2));
    assert!(!specialized || ORDER == MAX_ORDER);
    assert_eq!(input.len(), output.len());
    let length = i32::try_from(input.len()).expect("input length fits the SDK signed length");
    // SAFETY: Both signal buffers have the given length, state and coefficients
    // have ORDER elements, and the specialized filter is only used for order 16.
    unsafe {
        ffi::synthesis(
            input.as_ptr(),
            coefficients.as_ptr(),
            gain,
            state.as_mut_ptr(),
            output.as_mut_ptr(),
            length,
            ORDER as i32,
            i32::from(specialized),
        )
    };
}

pub fn interpolate<const ORDER: usize>(
    first: &[i32; ORDER],
    second: &[i32; ORDER],
    weight: usize,
) -> [i32; ORDER] {
    assert!(ORDER <= MAX_ORDER && weight <= 4);
    let mut output = [0; ORDER];
    // SAFETY: The three arrays cover ORDER words, and the Q2 weight is in range.
    unsafe {
        ffi::interpolate(
            output.as_mut_ptr(),
            first.as_ptr(),
            second.as_ptr(),
            weight as i32,
            ORDER as i32,
        )
    };
    output
}

pub fn decode_pitch(lag: usize, contour: usize, rate_khz: i32) -> Option<[i32; SUBFRAMES]> {
    let mut output = [0; SUBFRAMES];
    let lag = i32::try_from(lag).ok()?;
    let contour = i32::try_from(contour).ok()?;
    // SAFETY: The bridge validates both indices and the rate, and output has four writable words.
    let valid = unsafe { ffi::decode_pitch(lag, contour, output.as_mut_ptr(), rate_khz) };
    (valid != 0).then_some(output)
}

pub fn quantize(
    gains: &mut [i32; SUBFRAMES],
    previous: &mut i32,
    conditional: bool,
) -> [i32; SUBFRAMES] {
    let mut indices = [0; SUBFRAMES];
    // SAFETY: Both arrays cover four words and previous is an independent writable word.
    unsafe {
        ffi::quantize(
            indices.as_mut_ptr(),
            gains.as_mut_ptr(),
            previous,
            i32::from(conditional),
        )
    };
    indices
}

pub fn dequantize(
    indices: &[i32; SUBFRAMES],
    previous: &mut i32,
    conditional: bool,
) -> [i32; SUBFRAMES] {
    let mut gains = [0; SUBFRAMES];
    // SAFETY: Both arrays cover four words and previous is an independent writable word.
    unsafe {
        ffi::dequantize(
            gains.as_mut_ptr(),
            indices.as_ptr(),
            previous,
            i32::from(conditional),
        )
    };
    gains
}
