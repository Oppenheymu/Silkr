//! Shared limits from `SKP_Silk_define.h` used by the Rust codec.

// Copyright (c) 2006-2012, Skype Limited. See NOTICE for license terms.

use crate::InternalSampleRate;

pub const FRAME_DURATION_MS: u64 = 20;
pub const MAX_FRAMES_PER_PACKET: usize = 5;
pub const MAX_PACKET_BYTES: usize = 1024;

pub(crate) const MAX_FRAME_LENGTH: usize = frame_length(InternalSampleRate::Hz24000);
pub(crate) const NB_SUBFR: usize = 4;
pub(crate) const LTP_ORDER: usize = 5;
pub(crate) const MIN_LPC_ORDER: usize = 10;
pub(crate) const MAX_LPC_ORDER: usize = 16;
pub(crate) const NLSF_MSVQ_MAX_CB_STAGES: usize = 10;
pub(crate) const SHELL_CODEC_FRAME_LENGTH: usize = 16;
pub(crate) const MAX_NB_SHELL_BLOCKS: usize = MAX_FRAME_LENGTH / SHELL_CODEC_FRAME_LENGTH;
pub(crate) const N_RATE_LEVELS: usize = 10;
pub(crate) const MAX_PULSES: usize = 18;

pub(crate) const fn frame_length(rate: InternalSampleRate) -> usize {
    rate.hz() as usize * FRAME_DURATION_MS as usize / 1000
}
