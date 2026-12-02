//! Direct reference for native-rate synthesis, including the decoder high-pass filter.

use core::ffi::{c_int, c_void};

use super::{
    MAX_INTERNAL_SAMPLES, PcmBuffer,
    dec_api::{NativeState, check_payload, status, written_slice},
};

unsafe extern "C" {
    fn silkr_oracle_decode_frame(
        state: *mut c_void,
        payload: *const u8,
        length: c_int,
        pcm: *mut i16,
        written: *mut c_int,
    ) -> c_int;
}

pub struct Decoder(NativeState);

impl Decoder {
    pub fn new() -> Result<Self, i32> {
        NativeState::decoder().map(Self)
    }

    /// Decodes a standalone 20 ms packet or one frame of packet loss.
    pub fn decode(&mut self, payload: &[u8]) -> Result<Vec<i16>, i32> {
        check_payload(payload)?;
        let mut pcm = PcmBuffer([0; MAX_INTERNAL_SAMPLES]);
        let mut written = 0;
        // SAFETY: This state is uniquely owned. The bridge checks packet shape and
        // pitch bounds. The PCM buffer has capacity for any internal frame size.
        status(unsafe {
            silkr_oracle_decode_frame(
                self.0.as_ptr(),
                payload.as_ptr(),
                payload.len() as c_int,
                pcm.0.as_mut_ptr(),
                &mut written,
            )
        })?;
        Ok(written_slice(&pcm.0, written)?.to_vec())
    }
}
