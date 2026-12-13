//! Synchronous exchange buffer owned by one WebAssembly instance.
//!
//! JavaScript only writes to the reserved input region, between calls. No
//! host-supplied address is ever dereferenced. The module imports no callbacks.

use core::cell::RefCell;
use silkr_core::{
    DecodeOptions, EncodeOptions, Error, Limits, decode_silk_with_limits, duration_ms,
    encode_silk_with_limits,
};

#[derive(Default)]
struct Exchange {
    bytes: Vec<u8>,
    limits: Limits,
    error: Option<&'static str>,
}

thread_local! {
    static BUFFER: RefCell<Exchange> = RefCell::default();
}

// SAFETY: Each exported symbol has a unique silkr_ name in this standalone module.
#[unsafe(no_mangle)]
pub extern "C" fn silkr_prepare(length: usize, max_output: u64, max_duration: u64) -> usize {
    BUFFER.with_borrow_mut(|buffer| {
        *buffer = Exchange::default();
        if buffer.bytes.try_reserve_exact(length).is_err() {
            return 0;
        }
        buffer.bytes.resize(length, 0);
        buffer.limits.max_output_bytes = Some(max_output);
        buffer.limits.max_duration_ms = Some(max_duration);
        buffer.bytes.as_mut_ptr() as usize
    })
}

// Positive lengths describe the output. Negative lengths describe an ASCII
// error code in static storage, so reporting allocation failure needs no heap.
fn run(operation: impl FnOnce(&[u8], Limits) -> Result<Vec<u8>, Error>) -> i32 {
    BUFFER.with_borrow_mut(|buffer| match operation(&buffer.bytes, buffer.limits) {
        Ok(output) => {
            buffer.bytes = output;
            buffer.error = None;
            buffer.bytes.len() as i32
        }
        Err(error) => {
            buffer.error = Some(error.code());
            -(error.code().len() as i32)
        }
    })
}

// SAFETY: silkr_encode is a unique symbol in the standalone module.
#[unsafe(no_mangle)]
pub extern "C" fn silkr_encode(
    rate: u32,
    bitrate: u32,
    internal: u32,
    complexity: u32,
    loss: u32,
    flags: u32,
) -> i32 {
    run(|pcm, limits| {
        let options = EncodeOptions {
            sample_rate: rate.try_into()?,
            bit_rate: bitrate.try_into()?,
            max_internal_sample_rate: internal.try_into()?,
            complexity: complexity.try_into()?,
            packet_loss_percentage: loss.try_into()?,
            use_dtx: flags & 1 != 0,
            use_in_band_fec: flags & 2 != 0,
            tencent_header: flags & 4 != 0,
        };
        encode_silk_with_limits(pcm, options, limits)
    })
}

// SAFETY: silkr_decode is a unique symbol in the standalone module.
#[unsafe(no_mangle)]
pub extern "C" fn silkr_decode(rate: u32, plc: u32) -> i32 {
    run(|silk, limits| {
        let options = DecodeOptions {
            sample_rate: rate.try_into()?,
            loss_concealment: plc != 0,
        };
        decode_silk_with_limits(silk, options, limits)
    })
}

// SAFETY: silkr_duration is a unique symbol in the standalone module.
#[unsafe(no_mangle)]
pub extern "C" fn silkr_duration() -> i32 {
    run(|silk, _| Ok(duration_ms(silk)?.to_le_bytes().to_vec()))
}

// SAFETY: silkr_result is a unique symbol in the standalone module.
#[unsafe(no_mangle)]
pub extern "C" fn silkr_result() -> usize {
    BUFFER.with_borrow(|buffer| buffer.error.map_or(buffer.bytes.as_ptr(), str::as_ptr) as usize)
}

// SAFETY: silkr_release is a unique symbol in the standalone module.
#[unsafe(no_mangle)]
pub extern "C" fn silkr_release() {
    BUFFER.with_borrow_mut(|buffer| *buffer = Exchange::default());
}
