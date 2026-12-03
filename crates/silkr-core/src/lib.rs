//! Portable fixed-point SILK v3 encoding, decoding, and container framing.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

mod codec;
mod decoder;
mod dsp;
mod encoder;
mod entropy;
mod error;
// Internal codec components exposed for differential integration tests.
#[doc(hidden)]
pub mod fixed;
mod framing;
mod lpc;
mod options;
mod pitch;
mod resampler;
#[doc(hidden)]
pub mod tables;

pub use codec::define::{FRAME_DURATION_MS, MAX_FRAMES_PER_PACKET, MAX_PACKET_BYTES};
pub use decoder::{Decoder, FrameInfo, PacketInfo, decode_silk, inspect_packet};
pub use encoder::{Encoder, encode_silk};
pub use error::Error;
pub use framing::{
    Container, Header, Packet, STANDARD_HEADER, TENCENT_HEADER, Writer, get_duration,
};
pub use options::{
    BitRate, Complexity, DecodeOptions, EncodeOptions, InternalSampleRate, PacketLossPercentage,
    SampleRate,
};
