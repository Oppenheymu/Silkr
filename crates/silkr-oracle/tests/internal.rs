//! Internal module-level differential tests comparing `silkr` stages against the C SDK oracle.

#![forbid(unsafe_code)]
#![allow(
    dead_code,
    unreachable_pub,
    unused_imports,
    clippy::unwrap_used,
    clippy::panic,
    clippy::std_instead_of_core
)]

extern crate alloc;

#[path = "../../silkr/src/codec/mod.rs"]
mod codec;
#[path = "../../silkr/src/decoder/mod.rs"]
mod decoder;
#[path = "../../silkr/src/dsp/mod.rs"]
mod dsp;
#[path = "../../silkr/src/encoder/mod.rs"]
mod encoder;
#[path = "../../silkr/src/entropy/mod.rs"]
mod entropy;
#[path = "../../silkr/src/error.rs"]
mod error;
#[path = "../../silkr/src/fixed/mod.rs"]
mod fixed;
#[path = "../../silkr/src/framing.rs"]
mod framing;
#[path = "../../silkr/src/limits.rs"]
mod limits;
use limits::Limits;
#[path = "../../silkr/src/lpc/mod.rs"]
mod lpc;
#[path = "../../silkr/src/options.rs"]
mod options;
#[path = "../../silkr/src/pitch/mod.rs"]
mod pitch;
#[path = "../../silkr/src/resampler/mod.rs"]
mod resampler;
#[path = "../../silkr/src/tables/mod.rs"]
mod tables;

use codec::define::{FRAME_DURATION_MS, MAX_FRAMES_PER_PACKET, MAX_PACKET_BYTES};
use error::Error;
use framing::{Container, Header, Packet, Writer};
use options::{BitRate, Complexity, DecodeOptions, EncodeOptions, InternalSampleRate, SampleRate};

#[path = "internal/mod.rs"]
mod suite;
