//! Reference entry points for differential tests against the vendored SDK.

pub mod dec_api;
pub mod decode_frame;
pub mod decoder_core;
pub mod dsp;
pub mod encoder;
pub mod entropy;
pub mod fixed;
pub mod lpc_dec;
pub mod lpc_enc;
pub mod nlsf_enc;
pub mod nsq;
pub mod pitch_enc;
pub mod pred_enc;
pub mod resampler;
pub mod shaping;
pub mod tables;
pub mod vad_bw;

use core::ffi::{CStr, c_char};

const MAX_PACKET_BYTES: usize = 1024;
const MAX_FRAMES_PER_PACKET: usize = 5;
const MAX_INTERNAL_SAMPLES: usize = 480;

#[repr(align(4))]
struct PcmBuffer<const N: usize>([i16; N]);

unsafe extern "C" {
    fn SKP_Silk_SDK_get_version() -> *const c_char;
}

/// Returns the version reported by the linked Skype SILK SDK.
pub fn sdk_version() -> &'static CStr {
    // SAFETY: The SDK returns a pointer to a static, NUL-terminated string.
    unsafe { CStr::from_ptr(SKP_Silk_SDK_get_version()) }
}
