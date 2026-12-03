//! Continuous stream encoding through the SDK's public C API.

use core::ffi::c_int;

use super::MAX_PACKET_BYTES;
use super::dec_api::{EncoderOptions, INVALID_INPUT, packet_samples, status, written_slice};

// Matches SKP_SILK_SDK_EncControlStruct in SKP_Silk_control.h.
#[repr(C)]
struct Control {
    input_rate: i32,
    internal_rate: i32,
    packet_samples: c_int,
    bit_rate: i32,
    packet_loss: c_int,
    complexity: c_int,
    fec: c_int,
    dtx: c_int,
}

unsafe extern "C" {
    fn silkr_oracle_encode_stream(
        settings: *const Control,
        pcm: *const i16,
        packets: c_int,
        output: *mut u8,
        lengths: *mut i16,
    ) -> c_int;
}

/// Encodes complete packets with one initialized SDK encoder, applying options per packet.
pub fn encode_stream<'a>(
    options: impl IntoIterator<Item = &'a EncoderOptions>,
    pcm: &[i16],
) -> Result<Vec<Vec<u8>>, i32> {
    let mut settings = Vec::new();
    let mut total_samples = 0usize;
    for options in options {
        let samples = packet_samples(options)?;
        total_samples = total_samples.checked_add(samples).ok_or(INVALID_INPUT)?;
        settings.push(Control {
            input_rate: options.input_rate,
            internal_rate: options.internal_rate,
            packet_samples: samples as c_int,
            bit_rate: options.bit_rate,
            packet_loss: options.packet_loss,
            complexity: options.complexity,
            fec: options.fec.into(),
            dtx: options.dtx.into(),
        });
    }
    if pcm.len() != total_samples {
        return Err(INVALID_INPUT);
    }
    let packets = settings.len();
    let count = c_int::try_from(packets).map_err(|_| INVALID_INPUT)?;
    let mut output = vec![[0; MAX_PACKET_BYTES]; packets];
    let mut lengths = vec![0; packets];
    // SAFETY: The settings have been validated. The input contains count complete
    // packets, with one output slot and one length entry per packet.
    status(unsafe {
        silkr_oracle_encode_stream(
            settings.as_ptr(),
            pcm.as_ptr(),
            count,
            output.as_mut_ptr().cast(),
            lengths.as_mut_ptr(),
        )
    })?;
    output
        .iter()
        .zip(lengths)
        .map(|(slot, length)| Ok(written_slice(slot, i32::from(length))?.to_vec()))
        .collect()
}
