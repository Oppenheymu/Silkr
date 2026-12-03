//! Portable types, file framing, and codec primitives for SILK v3.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

mod codec;
mod decoder;
#[expect(
    dead_code,
    reason = "staged DSP ports have consumers tracked in docs/migration-status.md"
)]
mod dsp;
#[expect(
    dead_code,
    reason = "staged encoder prediction consumers are tracked in docs/migration-status.md"
)]
mod encoder;
#[expect(
    dead_code,
    reason = "staged entropy consumers are tracked in docs/migration-status.md"
)]
mod entropy;
mod error;
// Internal codec components exposed for differential integration tests.
#[doc(hidden)]
pub mod fixed;
mod framing;
#[expect(
    dead_code,
    reason = "staged LPC and gain consumers are tracked in docs/migration-status.md"
)]
mod lpc;
mod options;
mod pitch;
#[expect(
    dead_code,
    reason = "staged resampler consumers are tracked in docs/migration-status.md"
)]
mod resampler;
#[doc(hidden)]
pub mod tables;

pub use codec::define::{FRAME_DURATION_MS, MAX_FRAMES_PER_PACKET, MAX_PACKET_BYTES};
pub use decoder::{Decoder, FrameInfo, PacketInfo, decode_silk, inspect_packet};
pub use error::Error;
pub use framing::{
    Container, Header, Packet, STANDARD_HEADER, TENCENT_HEADER, Writer, get_duration,
};
pub use options::{
    BitRate, Complexity, DecodeOptions, EncodeOptions, InternalSampleRate, PacketLossPercentage,
    SampleRate,
};
