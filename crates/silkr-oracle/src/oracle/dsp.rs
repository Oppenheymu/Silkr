//! Fixed-point DSP reference calls into the original SDK.

mod ffi {
    unsafe extern "C" {
        #[link_name = "SKP_Silk_lin2log"]
        pub(super) fn lin2log(input: i32) -> i32;
        #[link_name = "SKP_Silk_log2lin"]
        pub(super) fn log2lin(input: i32) -> i32;
        #[link_name = "silkr_oracle_sigm_q15"]
        pub(super) fn sigm_q15(input: i32) -> i32;
        #[link_name = "silkr_oracle_sum_sqr_shift"]
        pub(super) fn sum_sqr_shift(energy: *mut i32, shift: *mut i32, input: *const i16, len: i32);
        #[link_name = "SKP_Silk_inner_prod_aligned"]
        pub(super) fn inner_prod_aligned(left: *const i16, right: *const i16, len: i32) -> i32;
        #[link_name = "SKP_Silk_inner_prod16_aligned_64"]
        pub(super) fn inner_prod16_aligned_64(left: *const i16, right: *const i16, len: i32)
        -> i64;
        #[link_name = "SKP_Silk_int16_array_maxabs"]
        pub(super) fn array_maxabs(input: *const i16, len: i32) -> i16;
        #[link_name = "SKP_Silk_scale_copy_vector16"]
        pub(super) fn scale_copy_vector16(output: *mut i16, input: *const i16, gain: i32, len: i32);
        #[link_name = "SKP_Silk_scale_vector32_Q26_lshift_18"]
        pub(super) fn scale_vector32_q26_lshift_18(data: *mut i32, gain: i32, len: i32);
        #[link_name = "SKP_Silk_insertion_sort_increasing"]
        pub(super) fn insertion_sort_increasing(
            values: *mut i32,
            indices: *mut i32,
            len: i32,
            count: i32,
        );
        #[link_name = "SKP_Silk_insertion_sort_decreasing_int16"]
        pub(super) fn insertion_sort_decreasing_int16(
            values: *mut i16,
            indices: *mut i32,
            len: i32,
            count: i32,
        );
        #[link_name = "SKP_Silk_insertion_sort_increasing_all_values"]
        pub(super) fn insertion_sort_increasing_all_values(values: *mut i32, len: i32);
        #[link_name = "SKP_Silk_biquad"]
        pub(super) fn biquad(
            input: *const i16,
            b: *const i16,
            a: *const i16,
            state: *mut i32,
            output: *mut i16,
            len: i32,
        );
        #[link_name = "SKP_Silk_biquad_alt"]
        pub(super) fn biquad_alt(
            input: *const i16,
            b: *const i32,
            a: *const i32,
            state: *mut i32,
            output: *mut i16,
            len: i32,
        );
        #[link_name = "SKP_Silk_MA_Prediction"]
        pub(super) fn ma_prediction(
            input: *const i16,
            coefficients: *const i16,
            state: *mut i32,
            output: *mut i16,
            len: i32,
            order: i32,
        );
        #[link_name = "SKP_Silk_LPC_analysis_filter"]
        pub(super) fn lpc_analysis_filter(
            input: *const i16,
            coefficients: *const i16,
            state: *mut i16,
            output: *mut i16,
            len: i32,
            order: i32,
        );
        #[link_name = "SKP_Silk_ana_filt_bank_1"]
        pub(super) fn ana_filt_bank_1(
            input: *const i16,
            state: *mut i32,
            low: *mut i16,
            high: *mut i16,
            len: i32,
        );
    }
}

fn sdk_len<T>(slice: &[T]) -> i32 {
    i32::try_from(slice.len()).expect("slice length fits the SDK signed length")
}

pub fn lin2log(input: i32) -> i32 {
    // SAFETY: This entry point takes only a scalar and uses a masked rotation.
    unsafe { ffi::lin2log(input) }
}

pub fn log2lin(input: i32) -> i32 {
    // SAFETY: The SDK clips the input before computing either shift count.
    unsafe { ffi::log2lin(input) }
}

pub fn sigm_q15(input: i32) -> i32 {
    // SAFETY: The bridge guards the minimum word before the SDK negates it.
    unsafe { ffi::sigm_q15(input) }
}

pub fn sum_sqr_shift(input: &[i16]) -> (i32, u32) {
    let len = sdk_len(input);
    let (mut energy, mut shift) = (0, 0);
    // SAFETY: The input has len elements and both output pointers are valid.
    // The bridge handles empty slices before the SDK can read a sample.
    unsafe { ffi::sum_sqr_shift(&mut energy, &mut shift, input.as_ptr(), len) };
    (energy, shift as u32)
}

pub fn inner_prod_aligned(left: &[i16], right: &[i16]) -> i32 {
    assert_eq!(left.len(), right.len());
    let len = sdk_len(left);
    // SAFETY: Both slices have len elements. The generic C path loads halfwords.
    unsafe { ffi::inner_prod_aligned(left.as_ptr(), right.as_ptr(), len) }
}

pub fn inner_prod16_aligned_64(left: &[i16], right: &[i16]) -> i64 {
    assert_eq!(left.len(), right.len());
    let len = sdk_len(left);
    // SAFETY: Both slices have len elements. The generic C path loads halfwords.
    unsafe { ffi::inner_prod16_aligned_64(left.as_ptr(), right.as_ptr(), len) }
}

pub fn array_maxabs(input: &[i16]) -> i16 {
    let len = sdk_len(input);
    // SAFETY: The input has len elements and the SDK handles zero length.
    unsafe { ffi::array_maxabs(input.as_ptr(), len) }
}

pub fn scale_copy_vector16(output: &mut [i16], input: &[i16], gain_q16: i32) {
    assert_eq!(output.len(), input.len());
    let len = sdk_len(input);
    // SAFETY: The two disjoint slices have len elements each.
    unsafe { ffi::scale_copy_vector16(output.as_mut_ptr(), input.as_ptr(), gain_q16, len) }
}

pub fn scale_vector32_q26_lshift_18(data: &mut [i32], gain_q26: i32) {
    let len = sdk_len(data);
    // SAFETY: The SDK modifies exactly len elements in the mutable slice.
    unsafe { ffi::scale_vector32_q26_lshift_18(data.as_mut_ptr(), gain_q26, len) }
}

pub fn insertion_sort_increasing(values: &mut [i32], indices: &mut [i32]) {
    assert!(indices.len() <= values.len());
    if indices.is_empty() {
        return;
    }
    let (len, count) = (sdk_len(values), sdk_len(indices));
    // SAFETY: The SDK accesses len values and count indices with 0 < count <= len.
    unsafe { ffi::insertion_sort_increasing(values.as_mut_ptr(), indices.as_mut_ptr(), len, count) }
}

pub fn insertion_sort_decreasing_int16(values: &mut [i16], indices: &mut [i32]) {
    assert!(indices.len() <= values.len());
    if indices.is_empty() {
        return;
    }
    let (len, count) = (sdk_len(values), sdk_len(indices));
    // SAFETY: The SDK accesses len values and count indices with 0 < count <= len.
    unsafe {
        ffi::insertion_sort_decreasing_int16(values.as_mut_ptr(), indices.as_mut_ptr(), len, count)
    }
}

pub fn insertion_sort_increasing_all_values(values: &mut [i32]) {
    if values.is_empty() {
        return;
    }
    let len = sdk_len(values);
    // SAFETY: The SDK modifies len elements, with len positive.
    unsafe { ffi::insertion_sort_increasing_all_values(values.as_mut_ptr(), len) }
}

pub fn biquad(input: &[i16], b: &[i16; 3], a: &[i16; 2], state: &mut [i32; 2], output: &mut [i16]) {
    assert_eq!(output.len(), input.len());
    let len = sdk_len(input);
    // SAFETY: Fixed arrays provide all taps and state. Both signal slices have len samples.
    unsafe {
        ffi::biquad(
            input.as_ptr(),
            b.as_ptr(),
            a.as_ptr(),
            state.as_mut_ptr(),
            output.as_mut_ptr(),
            len,
        )
    }
}

pub fn biquad_alt(
    input: &[i16],
    b: &[i32; 3],
    a: &[i32; 2],
    state: &mut [i32; 2],
    output: &mut [i16],
) {
    assert_eq!(output.len(), input.len());
    let len = sdk_len(input);
    // SAFETY: Fixed arrays provide the taps and state. The scalar loop processes
    // one sample per iteration and both signal slices have len samples.
    unsafe {
        ffi::biquad_alt(
            input.as_ptr(),
            b.as_ptr(),
            a.as_ptr(),
            state.as_mut_ptr(),
            output.as_mut_ptr(),
            len,
        )
    }
}

pub fn ma_prediction(input: &[i16], coefficients: &[i16], state: &mut [i32], output: &mut [i16]) {
    assert_eq!(output.len(), input.len());
    assert_eq!(state.len(), coefficients.len());
    assert!(!state.is_empty());
    let (len, order) = (sdk_len(input), sdk_len(coefficients));
    // SAFETY: Both signals have len samples. Nonempty coefficient and state
    // slices have order elements each.
    unsafe {
        ffi::ma_prediction(
            input.as_ptr(),
            coefficients.as_ptr(),
            state.as_mut_ptr(),
            output.as_mut_ptr(),
            len,
            order,
        )
    }
}

pub fn lpc_analysis_filter(
    input: &[i16],
    coefficients: &[i16],
    state: &mut [i16],
    output: &mut [i16],
) {
    assert_eq!(output.len(), input.len());
    assert_eq!(state.len(), coefficients.len());
    // The SDK uses a signed halfword multiply for pair indices.
    assert!((2..=65_536).contains(&state.len()) && state.len().is_multiple_of(2));
    let (len, order) = (sdk_len(input), sdk_len(coefficients));
    // SAFETY: Both signals have len samples and the coefficient and state
    // slices have a positive, even order within the SDK index range.
    unsafe {
        ffi::lpc_analysis_filter(
            input.as_ptr(),
            coefficients.as_ptr(),
            state.as_mut_ptr(),
            output.as_mut_ptr(),
            len,
            order,
        )
    }
}

pub fn ana_filt_bank_1(input: &[i16], state: &mut [i32; 2], low: &mut [i16], high: &mut [i16]) {
    assert_eq!(low.len(), input.len() / 2);
    assert_eq!(high.len(), input.len() / 2);
    let len = sdk_len(input);
    // SAFETY: The input has len samples, the outputs have len / 2 samples each,
    // and the fixed array provides both state words.
    unsafe {
        ffi::ana_filt_bank_1(
            input.as_ptr(),
            state.as_mut_ptr(),
            low.as_mut_ptr(),
            high.as_mut_ptr(),
            len,
        )
    }
}
