//! Encoder redundancy slots retained across packets.

// Derived from the Skype SILK SDK 1.0.9 fixed-point implementation.
// Copyright (c) 2006-2012, Skype Limited. See NOTICE for license terms.

use crate::codec::define::{MAX_LBRR_DELAY, MAX_PACKET_BYTES};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LbrrUsage {
    None,
    NextPacket,
    TwoPacketsLater,
}

pub(crate) struct LbrrSlot {
    pub(crate) payload: [u8; MAX_PACKET_BYTES],
    pub(crate) bytes: usize,
    pub(crate) usage: LbrrUsage,
}

pub(crate) fn reset(slots: &mut [LbrrSlot; MAX_LBRR_DELAY]) {
    for slot in slots {
        slot.usage = LbrrUsage::None;
    }
}
