//! Read-only tables for the SILK v3 codec.

pub mod gain;
#[expect(dead_code, reason = "the staged LPC port uses the cosine table")]
pub(crate) mod lsf_cos;
pub mod ltp;
pub mod misc;
pub mod nlsf;
#[expect(dead_code, reason = "the staged pitch port uses the contour tables")]
pub(crate) mod pitch_contour;
pub mod pitch_lag;
pub mod pulses;
pub mod sign;
pub mod type_offset;
