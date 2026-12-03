//! Noise shaping quantization for the fixed-point encoder.

#[path = "nsq.rs"]
mod standard;
mod state;

pub(crate) use state::{FrameControl, NsqState};
