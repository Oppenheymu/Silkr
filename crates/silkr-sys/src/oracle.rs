//! Reference entry points for differential tests against the vendored SDK.

pub mod decoder_core;
pub mod dsp;
pub mod entropy;
pub mod fixed;
pub mod lpc_dec;
pub mod resampler;
pub mod tables;

use core::ffi::{CStr, c_char};

unsafe extern "C" {
    fn SKP_Silk_SDK_get_version() -> *const c_char;
}

/// Returns the version reported by the linked Skype SILK SDK.
pub fn sdk_version() -> &'static CStr {
    // SAFETY: The SDK returns a pointer to a static, NUL-terminated string.
    unsafe { CStr::from_ptr(SKP_Silk_SDK_get_version()) }
}
