//! Safe input and output shapes for the SDK entropy references.

mod parameters;

pub use parameters::{DecodeFrame, EncodeFrame, decode_parameters, encode_parameters, encode_pcm};

use super::{MAX_INTERNAL_SAMPLES as MAX_FRAME, MAX_PACKET_BYTES as MAX_BYTES};

const SHELL_LEN: usize = 16;

unsafe extern "C" {
    fn silkr_entropy_range_encode(
        models: *const u8,
        symbols: *const u8,
        count: i32,
        capacity: i32,
        output: *mut u8,
        bits: *mut i32,
    ) -> i32;
    fn silkr_entropy_range_decode(
        models: *const u8,
        count: i32,
        payload: *const u8,
        length: i32,
        symbols: *mut i32,
        bits: *mut i32,
    ) -> i32;
    fn silkr_entropy_shell(input: *const i32, decoded: *mut i32, output: *mut u8) -> i32;
    fn silkr_entropy_signs(
        input: *const i8,
        count: i32,
        signal: i32,
        offset: i32,
        rate: i32,
        decoded: *mut i32,
        output: *mut u8,
    ) -> i32;
    fn silkr_entropy_pulses_encode(
        pulses: *const i8,
        count: i32,
        signal: i32,
        offset: i32,
        output: *mut u8,
    ) -> i32;
    fn silkr_entropy_pulses_decode(
        payload: *const u8,
        length: i32,
        count: i32,
        signal: i32,
        offset: i32,
        pulses: *mut i32,
        rate: *mut i32,
    ) -> i32;
}

fn payload(status: i32, bytes: &[u8; MAX_BYTES]) -> Result<Vec<u8>, i32> {
    if status < 0 {
        return Err(status);
    }
    Ok(bytes[..status as usize].to_vec())
}

pub fn range_encode(
    models: &[u8],
    symbols: &[u8],
    capacity: usize,
) -> Result<(Vec<u8>, Vec<i32>), i32> {
    assert_eq!(models.len(), symbols.len());
    assert!(models.iter().chain(symbols).all(|&index| index < 3));
    assert!(capacity <= MAX_BYTES);
    let count = i32::try_from(models.len()).expect("symbol count fits the SDK");
    let mut bits = vec![0; models.len()];
    let mut output = [0; MAX_BYTES];
    // SAFETY: Every model and symbol index is valid and both output slices have the required size.
    let status = unsafe {
        silkr_entropy_range_encode(
            models.as_ptr(),
            symbols.as_ptr(),
            count,
            capacity as i32,
            output.as_mut_ptr(),
            bits.as_mut_ptr(),
        )
    };
    Ok((payload(status, &output)?, bits))
}

pub fn range_decode(models: &[u8], payload: &[u8]) -> Result<(Vec<i32>, Vec<i32>), i32> {
    assert!(models.iter().all(|&index| index < 3));
    let count = i32::try_from(models.len()).expect("symbol count fits the SDK");
    let length = i32::try_from(payload.len()).map_err(|_| -8)?;
    let mut symbols = vec![0; models.len()];
    let mut bits = vec![0; models.len()];
    // SAFETY: The bridge checks payload size before use and writes at most count outputs per slice.
    let status = unsafe {
        silkr_entropy_range_decode(
            models.as_ptr(),
            count,
            payload.as_ptr(),
            length,
            symbols.as_mut_ptr(),
            bits.as_mut_ptr(),
        )
    };
    if status == 0 {
        Ok((symbols, bits))
    } else {
        Err(status)
    }
}

pub fn shell(input: &[i32; SHELL_LEN]) -> Result<(Vec<u8>, [i32; SHELL_LEN]), i32> {
    let mut decoded = [0; SHELL_LEN];
    let mut output = [0; MAX_BYTES];
    // SAFETY: Both pulse arrays have the fixed shell length and the bridge checks all amplitudes.
    let status =
        unsafe { silkr_entropy_shell(input.as_ptr(), decoded.as_mut_ptr(), output.as_mut_ptr()) };
    Ok((payload(status, &output)?, decoded))
}

pub fn signs(
    input: &[i8],
    unvoiced: bool,
    offset: bool,
    rate: usize,
) -> Result<(Vec<u8>, Vec<i32>), i32> {
    assert!(input.len() <= MAX_FRAME && rate < 9);
    let mut decoded = vec![0; input.len()];
    let mut output = [0; MAX_BYTES];
    // SAFETY: The signal, offset, and rate select a valid CDF and the output buffers fit the frame.
    let status = unsafe {
        silkr_entropy_signs(
            input.as_ptr(),
            input.len() as i32,
            i32::from(unvoiced),
            i32::from(offset),
            rate as i32,
            decoded.as_mut_ptr(),
            output.as_mut_ptr(),
        )
    };
    Ok((payload(status, &output)?, decoded))
}

pub fn encode_pulses(input: &[i8], unvoiced: bool, offset: bool) -> Result<Vec<u8>, i32> {
    assert!(input.len() <= MAX_FRAME && input.len().is_multiple_of(SHELL_LEN));
    let mut output = [0; MAX_BYTES];
    // SAFETY: Pulse counts are whole SDK shell blocks and the output holds a full SDK packet.
    let status = unsafe {
        silkr_entropy_pulses_encode(
            input.as_ptr(),
            input.len() as i32,
            i32::from(unvoiced),
            i32::from(offset),
            output.as_mut_ptr(),
        )
    };
    payload(status, &output)
}

pub fn decode_pulses(
    payload: &[u8],
    count: usize,
    unvoiced: bool,
    offset: bool,
) -> Result<(Vec<i32>, i32), i32> {
    assert!(count <= MAX_FRAME && count.is_multiple_of(SHELL_LEN));
    let length = i32::try_from(payload.len()).map_err(|_| -8)?;
    let mut decoded = vec![0; count];
    let mut rate = 0;
    // SAFETY: The output spans count samples, the signal and offset are valid, and the SDK
    // bounds lookahead, escape counts and amplitudes on the supplied payload.
    let status = unsafe {
        silkr_entropy_pulses_decode(
            payload.as_ptr(),
            length,
            count as i32,
            i32::from(unvoiced),
            i32::from(offset),
            decoded.as_mut_ptr(),
            &mut rate,
        )
    };
    if status == 0 {
        Ok((decoded, rate))
    } else {
        Err(status)
    }
}
