//! Safe Rust reference calls to the fixed-point Skype SILK SDK for tests.

#[cfg(feature = "oracle")]
mod ffi;

#[cfg(feature = "oracle")]
pub mod oracle;
