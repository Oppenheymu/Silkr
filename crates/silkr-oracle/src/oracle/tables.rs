//! Read-only views of ROM data compiled from the original SDK tables.

use core::{
    ffi::{CStr, c_char, c_int},
    slice,
};

unsafe extern "C" {
    fn silkr_oracle_table(name: *const c_char, size: &mut usize) -> *const u8;
    fn silkr_oracle_ltp(book: usize, field: c_int, size: &mut usize) -> *const u8;
    fn silkr_oracle_nlsf_stage_count(order: usize, book: usize) -> usize;
    fn silkr_oracle_nlsf(
        order: usize,
        book: usize,
        stage: usize,
        field: c_int,
        size: &mut usize,
    ) -> *const u8;
}

#[repr(i32)]
#[derive(Clone, Copy, Debug)]
pub enum LtpField {
    Cdf,
    Rates,
    Vectors,
}

#[repr(i32)]
#[derive(Clone, Copy, Debug)]
pub enum NlsfField {
    MinDelta,
    Vectors,
    Rates,
    Cdf,
    MiddleIndex,
}

/// Looks up an SDK table by its C symbol name.
pub fn by_symbol(name: &CStr) -> Option<&'static [u8]> {
    // SAFETY: The name is NUL-terminated and valid throughout the call.
    sdk_bytes(|size| unsafe { silkr_oracle_table(name.as_ptr(), size) })
}

/// Reads a table through the SDK's LTP codebook pointers.
pub fn ltp(book: usize, field: LtpField) -> Option<&'static [u8]> {
    // SAFETY: The C wrapper validates the selectors and writes to a valid size output.
    sdk_bytes(|size| unsafe { silkr_oracle_ltp(book, field as c_int, size) })
}

/// Returns the number of stages, or zero for an unknown codebook.
pub fn nlsf_stage_count(order: usize, book: usize) -> usize {
    // SAFETY: The C wrapper validates both selectors before indexing.
    unsafe { silkr_oracle_nlsf_stage_count(order, book) }
}

/// Reads data through the SDK's NLSF codebook and stage descriptors.
pub fn nlsf(order: usize, book: usize, stage: usize, field: NlsfField) -> Option<&'static [u8]> {
    // SAFETY: The C wrapper validates the selectors and writes to a valid size output.
    sdk_bytes(|size| unsafe { silkr_oracle_nlsf(order, book, stage, field as c_int, size) })
}

fn sdk_bytes(get: impl FnOnce(&mut usize) -> *const u8) -> Option<&'static [u8]> {
    let mut size = 0;
    let data = get(&mut size);
    if data.is_null() {
        return None;
    }
    // SAFETY: All private callers use SDK wrappers that return static scalar
    // or array storage and write its exact byte size on success.
    Some(unsafe { slice::from_raw_parts(data, size) })
}
