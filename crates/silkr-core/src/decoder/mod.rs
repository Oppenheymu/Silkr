//! Frame synthesis and decoder history for the fixed-point SILK codec.

// Derived from the Skype SILK SDK 1.0.9 fixed-point implementation.
// Copyright (c) 2006-2012, Skype Limited. See NOTICE for license terms.

pub(crate) mod cng;
pub(crate) mod lbrr;
pub(crate) mod plc;
pub(crate) mod state;
pub(crate) mod synthesis;

mod prediction;
