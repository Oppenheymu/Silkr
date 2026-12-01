//! Portable types and file framing for SILK v3.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

mod error;
// Internal codec components exposed for differential integration tests.
#[doc(hidden)]
pub mod fixed;
mod framing;
mod options;
#[doc(hidden)]
pub mod tables;

pub use error::Error;
pub use framing::{
    Container, FRAME_DURATION_MS, Header, MAX_FRAMES_PER_PACKET, MAX_PACKET_BYTES, Packet,
    STANDARD_HEADER, TENCENT_HEADER, Writer, get_duration,
};
pub use options::{
    BitRate, Complexity, DecodeOptions, EncodeOptions, InternalSampleRate, PacketLossPercentage,
    SampleRate,
};
