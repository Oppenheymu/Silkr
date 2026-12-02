//! Frame synthesis and decoder history for the fixed-point SILK codec.

// Derived from the Skype SILK SDK 1.0.9 fixed-point implementation.
// Copyright (c) 2006-2012, Skype Limited. See NOTICE for license terms.

pub(crate) mod cng;
#[expect(dead_code, reason = "LBRR reset is consumed by the session 17 encoder")]
pub(crate) mod lbrr;
pub(crate) mod plc;
pub(crate) mod state;
pub(crate) mod synthesis;

mod api;
mod frame;
mod packet;
mod prediction;

pub use api::{Decoder, decode_silk};
pub use packet::{FrameInfo, PacketInfo, inspect_packet};
