use crate::{MAX_PACKET_BYTES, fixed};
use silkr_oracle::oracle::decoder_core as sdk;

use crate::encoder::lbrr::slots::{self, LbrrSlot, LbrrUsage};

#[test]
fn lbrr_reset_clears_usage_and_preserves_each_payload() {
    let mut seed = 0x61da_57ae;
    let mut slots = [LbrrUsage::NextPacket, LbrrUsage::TwoPacketsLater].map(|usage| LbrrSlot {
        payload: core::array::from_fn(|_| {
            ({
                seed = fixed::rand32(seed);
                seed >> 24
            }) as u8
        }),
        bytes: if usage == LbrrUsage::NextPacket {
            0
        } else {
            MAX_PACKET_BYTES
        },
        usage,
    });
    let mut native = slots.each_ref().map(|slot| sdk::LbrrSlot {
        payload: slot.payload,
        bytes: slot.bytes as i32,
        usage: if slot.usage == LbrrUsage::NextPacket {
            1
        } else {
            2
        },
    });
    for _ in 0..2 {
        slots::reset(&mut slots);
        sdk::reset_lbrr(&mut native);
        for (actual, expected) in slots.iter().zip(&native) {
            assert_eq!(actual.payload, expected.payload);
            assert_eq!(actual.bytes as i32, expected.bytes);
            assert_eq!(actual.usage, LbrrUsage::None);
            assert_eq!(expected.usage, 0);
        }
    }
}
