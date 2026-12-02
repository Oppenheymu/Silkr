use super::{MAX_BYTES, MAX_FRAME, payload};
use crate::oracle::MAX_FRAMES_PER_PACKET as MAX_FRAMES;

const SUBFRAMES: usize = 4;
const LTP_ORDER: usize = 5;
const NLSF_STAGES: usize = 10;

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct EncodeFrame {
    pub signal: i32,
    pub offset: i32,
    pub gains: [i32; SUBFRAMES],
    pub nlsf: [i32; NLSF_STAGES],
    pub interp: i32,
    pub lag: i32,
    pub contour: i32,
    pub periodicity: i32,
    pub ltp: [i32; SUBFRAMES],
    pub scale: i32,
    pub seed: i32,
    pub vad: i32,
    pub termination: i32,
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct DecodeFrame {
    pub rate: i32,
    pub signal: i32,
    pub offset: i32,
    pub interp: i32,
    pub periodicity: i32,
    pub ltp_q14: [[i16; LTP_ORDER]; SUBFRAMES],
    pub ltp_scale_q14: i32,
    pub seed: i32,
    pub vad: i32,
    pub rate_level: i32,
    pub termination: i32,
    pub bytes_left: i32,
    pub pulses: [i32; MAX_FRAME],
}

impl DecodeFrame {
    const EMPTY: Self = Self {
        rate: 0,
        signal: 0,
        offset: 0,
        interp: 0,
        periodicity: 0,
        ltp_q14: [[0; LTP_ORDER]; SUBFRAMES],
        ltp_scale_q14: 0,
        seed: 0,
        vad: 0,
        rate_level: 0,
        termination: 0,
        bytes_left: 0,
        pulses: [0; MAX_FRAME],
    };
}

unsafe extern "C" {
    fn silkr_entropy_parameters_encode(
        rate: i32,
        frames: *const EncodeFrame,
        count: i32,
        pulses: *const i8,
        output: *mut u8,
    ) -> i32;
    fn silkr_entropy_parameters_decode(
        payload: *const u8,
        length: i32,
        frames: *mut DecodeFrame,
        decoded: *mut i32,
    ) -> i32;
    fn silkr_entropy_encode_pcm(rate: i32, pcm: *const i16, count: i32, output: *mut u8) -> i32;
}

pub fn encode_parameters(rate: i32, frames: &[EncodeFrame], pulses: &[i8]) -> Result<Vec<u8>, i32> {
    assert!(matches!(rate, 8 | 12 | 16 | 24));
    assert!((1..=MAX_FRAMES).contains(&frames.len()));
    assert_eq!(pulses.len(), rate as usize * 20 * frames.len());
    let mut output = [0; MAX_BYTES];
    // SAFETY: Frame records and pulses span the requested sample rate and frame count.
    // The bridge checks control indices against the SDK tables before encoding.
    let status = unsafe {
        silkr_entropy_parameters_encode(
            rate,
            frames.as_ptr(),
            frames.len() as i32,
            pulses.as_ptr(),
            output.as_mut_ptr(),
        )
    };
    payload(status, &output)
}

pub fn decode_parameters(payload: &[u8]) -> (Vec<DecodeFrame>, i32) {
    let Ok(length) = i32::try_from(payload.len()) else {
        return (Vec::new(), -8);
    };
    let mut frames = [DecodeFrame::EMPTY; MAX_FRAMES];
    let mut decoded = 0;
    // SAFETY: The bridge accepts the exact input length and writes no more than MAX_FRAMES
    // records, each with storage for the maximum SDK frame length.
    let status = unsafe {
        silkr_entropy_parameters_decode(payload.as_ptr(), length, frames.as_mut_ptr(), &mut decoded)
    };
    (frames[..decoded as usize].to_vec(), status)
}

pub fn encode_pcm(rate: i32, pcm: &[i16]) -> Result<Vec<u8>, i32> {
    assert!(matches!(rate, 8 | 12 | 16 | 24));
    let frame = rate as usize * 20;
    assert!(pcm.len().is_multiple_of(frame) && (1..=MAX_FRAMES).contains(&(pcm.len() / frame)));
    let mut output = [0; MAX_BYTES];
    // SAFETY: The input is a supported whole-frame packet and output capacity matches the SDK.
    let status = unsafe {
        silkr_entropy_encode_pcm(rate, pcm.as_ptr(), pcm.len() as i32, output.as_mut_ptr())
    };
    payload(status, &output)
}
