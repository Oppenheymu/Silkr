//! Stateful C SDK encoding, packet decoding, and inspection for differential tests.

use core::{
    ffi::{c_int, c_void},
    ptr::{self, NonNull},
};

use super::{MAX_FRAMES_PER_PACKET as MAX_FRAMES, MAX_PACKET_BYTES as MAX_BYTES, PcmBuffer};
use crate::ffi;

const MAX_SAMPLES: usize = 960;
pub(super) const INVALID_INPUT: i32 = -200;

unsafe extern "C" {
    fn silkr_oracle_sdk_decode(
        state: *mut c_void,
        rate: c_int,
        payload: *const u8,
        length: c_int,
        pcm: *mut i16,
        written: *mut c_int,
        metadata: *mut c_int,
    ) -> c_int;
    fn silkr_oracle_sdk_toc(
        payload: *const u8,
        length: c_int,
        fields: *mut c_int,
        vad: *mut c_int,
        signal: *mut c_int,
    );
    fn silkr_oracle_sdk_lbrr(
        payload: *const u8,
        length: c_int,
        delay: c_int,
        output: *mut u8,
    ) -> c_int;
}

pub(super) struct NativeState(NonNull<c_void>);

impl NativeState {
    fn create(init: impl FnOnce(&mut *mut c_void) -> c_int) -> Result<Self, i32> {
        let mut state = ptr::null_mut();
        status(init(&mut state))?;
        NonNull::new(state).map(Self).ok_or(INVALID_INPUT)
    }

    pub(super) fn decoder() -> Result<Self, i32> {
        Self::create(|state| {
            // SAFETY: The shim initializes an owned SDK decoder in the writable slot.
            unsafe { ffi::silkr_decoder_create(state) }
        })
    }

    pub(super) fn as_ptr(&mut self) -> *mut c_void {
        self.0.as_ptr()
    }
}

impl Drop for NativeState {
    fn drop(&mut self) {
        // SAFETY: The pointer is uniquely owned and was allocated by the shim.
        unsafe { ffi::silkr_state_free(self.0.as_ptr()) };
    }
}

/// Encoder options supported by the reference shim.
pub struct EncoderOptions {
    pub input_rate: i32,
    pub internal_rate: i32,
    pub frames_per_packet: usize,
    pub bit_rate: i32,
    pub complexity: i32,
    pub packet_loss: i32,
    pub fec: bool,
    pub dtx: bool,
}

pub struct Encoder {
    state: NativeState,
    packet_samples: usize,
}

pub(super) fn packet_samples(options: &EncoderOptions) -> Result<usize, i32> {
    if !valid_output_rate(options.input_rate)
        || !matches!(options.internal_rate, 8000 | 12000 | 16000 | 24000)
        || !(1..=MAX_FRAMES).contains(&options.frames_per_packet)
        || !(5000..=100_000).contains(&options.bit_rate)
        || !(0..=2).contains(&options.complexity)
        || !(0..=100).contains(&options.packet_loss)
    {
        return Err(INVALID_INPUT);
    }
    Ok((options.input_rate as usize / 50) * options.frames_per_packet)
}

impl Encoder {
    pub fn new(options: EncoderOptions) -> Result<Self, i32> {
        let packet_samples = packet_samples(&options)?;
        let state = NativeState::create(|state| {
            // SAFETY: The shim receives validated codec settings and a writable pointer slot.
            unsafe {
                ffi::silkr_encoder_create(
                    state,
                    options.input_rate,
                    options.internal_rate,
                    packet_samples as c_int,
                    options.bit_rate,
                    options.packet_loss,
                    options.complexity,
                    options.fec.into(),
                    options.dtx.into(),
                )
            }
        })?;
        Ok(Self {
            state,
            packet_samples,
        })
    }

    pub fn encode_packet(&mut self, pcm: &[i16]) -> Result<Vec<u8>, i32> {
        if pcm.len() != self.packet_samples {
            return Err(INVALID_INPUT);
        }
        let mut payload = [0; MAX_BYTES];
        let mut written = 0;
        // SAFETY: The encoder state is unique, the input fits its configured packet
        // size, and the payload buffer has the capacity expected by the shim.
        status(unsafe {
            ffi::silkr_encoder_packet(
                self.state.as_ptr(),
                pcm.as_ptr(),
                payload.as_mut_ptr(),
                &mut written,
            )
        })?;
        Ok(written_slice(&payload, written)?.to_vec())
    }
}

pub struct Decoder {
    state: NativeState,
    rate: i32,
}

pub struct DecodedPacket {
    pub pcm: Vec<i16>,
    pub frames_per_packet: usize,
    pub in_band_fec_offset: usize,
}

impl Decoder {
    pub fn new(rate: i32) -> Result<Self, i32> {
        if !valid_output_rate(rate) {
            return Err(INVALID_INPUT);
        }
        Ok(Self {
            state: NativeState::decoder()?,
            rate,
        })
    }

    pub fn decode_packet(&mut self, payload: &[u8]) -> Result<DecodedPacket, i32> {
        check_payload(payload)?;
        let mut pcm = Vec::new();
        let mut frame = PcmBuffer([0; MAX_SAMPLES]);
        for _ in 0..MAX_FRAMES {
            let mut written = 0;
            let mut metadata = [0; 3];
            // SAFETY: The decoder is uniquely owned. The payload length is checked, the
            // bridge guards the SDK's synthesis bounds, and both outputs have full capacity.
            status(unsafe {
                silkr_oracle_sdk_decode(
                    self.state.as_ptr(),
                    self.rate,
                    payload.as_ptr(),
                    payload.len() as c_int,
                    frame.0.as_mut_ptr(),
                    &mut written,
                    metadata.as_mut_ptr(),
                )
            })?;
            if written != self.rate / 50 {
                return Err(INVALID_INPUT);
            }
            pcm.extend_from_slice(written_slice(&frame.0, written)?);
            if metadata[0] == 0 {
                return Ok(DecodedPacket {
                    pcm,
                    frames_per_packet: metadata[1] as usize,
                    in_band_fec_offset: metadata[2] as usize,
                });
            }
        }
        Err(INVALID_INPUT)
    }
}

#[derive(Debug)]
pub struct PacketInfo {
    pub rate: i32,
    pub frames: usize,
    pub fec_delay: usize,
    pub vad: [i32; MAX_FRAMES],
    pub signal: [i32; MAX_FRAMES],
}

pub fn inspect_packet(payload: &[u8]) -> Result<PacketInfo, i32> {
    check_nonempty_payload(payload)?;
    let mut fields = [0; 4];
    let mut vad = [0; MAX_FRAMES];
    let mut signal = [0; MAX_FRAMES];
    // SAFETY: The payload length is in range, and the three output arrays match
    // the bridge's table-of-contents dimensions.
    unsafe {
        silkr_oracle_sdk_toc(
            payload.as_ptr(),
            payload.len() as c_int,
            fields.as_mut_ptr(),
            vad.as_mut_ptr(),
            signal.as_mut_ptr(),
        );
    }
    if fields[0] != 0 {
        return Err(INVALID_INPUT);
    }
    Ok(PacketInfo {
        rate: fields[2] * 1000,
        frames: fields[1] as usize,
        fec_delay: fields[3] as usize,
        vad,
        signal,
    })
}

pub fn redundancy(payload: &[u8], delay: usize) -> Result<Vec<u8>, i32> {
    check_nonempty_payload(payload)?;
    if !(1..=2).contains(&delay) {
        return Ok(Vec::new());
    }
    let mut output = [0; MAX_BYTES];
    // SAFETY: The payload is readable for its checked length, and the output can
    // hold any suffix that the SDK finds in it.
    let written = unsafe {
        silkr_oracle_sdk_lbrr(
            payload.as_ptr(),
            payload.len() as c_int,
            delay as c_int,
            output.as_mut_ptr(),
        )
    };
    Ok(written_slice(&output, written)?.to_vec())
}

fn valid_output_rate(rate: i32) -> bool {
    matches!(rate, 8000 | 12000 | 16000 | 24000 | 32000 | 44100 | 48000)
}

fn check_nonempty_payload(payload: &[u8]) -> Result<(), i32> {
    if payload.is_empty() {
        return Err(INVALID_INPUT);
    }
    check_payload(payload)
}

pub(super) fn check_payload(payload: &[u8]) -> Result<(), i32> {
    status(
        if payload.is_empty() || (4..=MAX_BYTES).contains(&payload.len()) {
            0
        } else {
            INVALID_INPUT
        },
    )
}

pub(super) fn status(code: i32) -> Result<(), i32> {
    if code == 0 { Ok(()) } else { Err(code) }
}

pub(super) fn written_slice<T>(output: &[T], written: i32) -> Result<&[T], i32> {
    let length = usize::try_from(written).map_err(|_| INVALID_INPUT)?;
    output.get(..length).ok_or(INVALID_INPUT)
}
