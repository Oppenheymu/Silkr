//! Safe Rust access to the fixed-point Skype SILK SDK.

#[cfg(feature = "engine")]
mod engine;
#[cfg(any(feature = "engine", feature = "oracle"))]
mod ffi;
#[cfg(feature = "engine")]
mod state;

#[cfg(feature = "oracle")]
pub mod oracle;

#[cfg(feature = "engine")]
pub use engine::{decode, encode, get_duration};
#[cfg(feature = "engine")]
pub use silkr_core::{DecodeOptions, EncodeOptions, Error};
#[cfg(feature = "engine")]
pub use state::{Decoder, Encoder, packet_frames};
