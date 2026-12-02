//! Fixed-point pitch analysis and reconstruction.

mod decode;
#[expect(
    dead_code,
    reason = "pitch analysis awaits the encoder consumers in docs/migration-status.md"
)]
pub(crate) mod encode;

pub(crate) use decode::decode_pitch;
