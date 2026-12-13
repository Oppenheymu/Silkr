//! Internal module-level differential tests comparing `silkr-core` stages against the C SDK oracle.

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

#[path = "../../silkr-core/src/codec/mod.rs"]
mod codec;
#[path = "../../silkr-core/src/decoder/mod.rs"]
mod decoder;
#[path = "../../silkr-core/src/dsp/mod.rs"]
mod dsp;
#[path = "../../silkr-core/src/encoder/mod.rs"]
mod encoder;
#[path = "../../silkr-core/src/entropy/mod.rs"]
mod entropy;
#[path = "../../silkr-core/src/error.rs"]
mod error;
#[path = "../../silkr-core/src/fixed/mod.rs"]
mod fixed;
#[path = "../../silkr-core/src/framing.rs"]
mod framing;
#[path = "../../silkr-core/src/limits.rs"]
mod limits;
use limits::Limits;
#[path = "../../silkr-core/src/lpc/mod.rs"]
mod lpc;
#[path = "../../silkr-core/src/options.rs"]
mod options;
#[path = "../../silkr-core/src/pitch/mod.rs"]
mod pitch;
#[path = "../../silkr-core/src/resampler/mod.rs"]
mod resampler;
#[path = "../../silkr-core/src/tables/mod.rs"]
mod tables;

use codec::define::{FRAME_DURATION_MS, MAX_FRAMES_PER_PACKET, MAX_PACKET_BYTES};
use error::Error;
use framing::{Container, Header, Packet, Writer};
use options::{BitRate, Complexity, DecodeOptions, EncodeOptions, InternalSampleRate, SampleRate};

#[path = "internal/mod.rs"]
mod suite;
