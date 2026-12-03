//! Frame synthesis and decoder history for the fixed-point SILK codec.

// Derived from the Skype SILK SDK 1.0.9 fixed-point implementation.
// Copyright (c) 2006-2012, Skype Limited. See NOTICE for license terms.

mod cng;
mod plc;
mod state;
mod synthesis;

mod api;
mod frame;
mod packet;
mod prediction;

pub use api::{Decoder, decode_silk};
pub use packet::{FrameInfo, PacketInfo, inspect_packet};

#[cfg(test)]
#[path = "../../tests/internal/decoder_core.rs"]
mod tests;
