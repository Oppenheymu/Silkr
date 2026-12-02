//! Stateful resampling with the vendored Skype SILK SDK.

use core::{ffi::c_void, ptr::NonNull};

unsafe extern "C" {
    fn silkr_oracle_resampler_new(input_rate: i32, output_rate: i32) -> *mut c_void;
    fn silkr_oracle_resampler_free(state: *mut c_void);
    fn silkr_oracle_resampler_clear(state: *mut c_void);
    fn silkr_oracle_resampler_process(
        state: *mut c_void,
        input: *const i16,
        len: i32,
        output: *mut i16,
        capacity: usize,
        written: *mut usize,
    ) -> i32;

    fn SKP_Silk_resampler_down2(state: *mut i32, output: *mut i16, input: *const i16, len: i32);
    fn SKP_Silk_resampler_down2_3(state: *mut i32, output: *mut i16, input: *const i16, len: i32);
    fn SKP_Silk_resampler_down3(state: *mut i32, output: *mut i16, input: *const i16, len: i32);
}

/// Owns a separately allocated and initialized SDK resampler.
pub struct Resampler(NonNull<c_void>);

impl Resampler {
    /// Returns no state if initialization fails.
    pub fn new(input_rate: i32, output_rate: i32) -> Option<Self> {
        // SAFETY: The bridge checks rate bounds and allocates the state in C.
        NonNull::new(unsafe { silkr_oracle_resampler_new(input_rate, output_rate) }).map(Self)
    }

    pub fn clear(&mut self) {
        // SAFETY: This instance exclusively owns the initialized SDK state.
        unsafe { silkr_oracle_resampler_clear(self.0.as_ptr()) };
    }

    /// Returns the output span or rejects a chunk outside the SDK buffer bounds.
    pub fn process(&mut self, input: &[i16], output: &mut [i16]) -> Option<usize> {
        // The maximum output ratio is 24:1. Keep the C size calculations in range.
        let len = i32::try_from(input.len())
            .ok()
            .filter(|&n| n <= i32::MAX / 24)?;
        let mut written = 0;
        // SAFETY: The slices are disjoint and the state is exclusive. The bridge
        // checks both the caller's output capacity and the SDK's internal buffers.
        let status = unsafe {
            silkr_oracle_resampler_process(
                self.0.as_ptr(),
                input.as_ptr(),
                len,
                output.as_mut_ptr(),
                output.len(),
                &mut written,
            )
        };
        (status == 0).then_some(written)
    }
}

impl Drop for Resampler {
    fn drop(&mut self) {
        // SAFETY: The bridge allocated this non-null state and it is freed once.
        unsafe { silkr_oracle_resampler_free(self.0.as_ptr()) };
    }
}

pub fn down2(state: &mut [i32; 2], output: &mut [i16], input: &[i16]) {
    let len = i32::try_from(input.len()).expect("input fits the SDK length");
    assert!(output.len() >= input.len() / 2);
    // SAFETY: The state has two words and C writes one output per complete pair.
    unsafe {
        SKP_Silk_resampler_down2(state.as_mut_ptr(), output.as_mut_ptr(), input.as_ptr(), len)
    };
}

pub fn down2_3(state: &mut [i32; 6], output: &mut [i16], input: &[i16]) {
    if input.is_empty() {
        return;
    }
    let len = i32::try_from(input.len()).expect("input fits the SDK length");
    assert!(output.len() >= input.len() / 3 * 2);
    // SAFETY: The state has six words. Each 480-sample batch contains complete
    // triples and C writes two samples per triple, skipping any partial group.
    unsafe {
        SKP_Silk_resampler_down2_3(state.as_mut_ptr(), output.as_mut_ptr(), input.as_ptr(), len)
    };
}

pub fn down3(state: &mut [i32; 8], output: &mut [i16], input: &[i16]) {
    if input.is_empty() {
        return;
    }
    let len = i32::try_from(input.len()).expect("input fits the SDK length");
    assert!(output.len() >= input.len() / 3);
    // SAFETY: The state has eight words and C writes one output per complete triple.
    unsafe {
        SKP_Silk_resampler_down3(state.as_mut_ptr(), output.as_mut_ptr(), input.as_ptr(), len)
    };
}
