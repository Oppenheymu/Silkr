use crate::{codec, fixed};
use silkr_oracle::oracle::lpc_enc as sdk;

#[path = "lpc_enc/correlations.rs"]
mod correlations;
#[path = "lpc_enc/prediction.rs"]
mod prediction;

use codec::define::{MAX_LPC_ORDER, MAX_SUBFRAME_LENGTH, MIN_LPC_ORDER, NB_SUBFR};

const ORDERS: [usize; 2] = [MIN_LPC_ORDER, MAX_LPC_ORDER];
const PCM_CAPACITY: usize = NB_SUBFR * (MAX_SUBFRAME_LENGTH + MAX_LPC_ORDER) + 1;

#[repr(align(4))]
struct AlignedPcm([i16; PCM_CAPACITY]);

fn words(seed: i32) -> impl Iterator<Item = i32> {
    core::iter::successors(Some(seed), |&value| Some(fixed::rand32(value))).skip(1)
}

fn fill_pcm(pcm: &mut [i16], trial: usize, random: &mut impl Iterator<Item = i32>) {
    pcm.fill(0);
    match trial {
        0 => {}
        1 => pcm[0] = i16::MIN,
        2 => pcm[pcm.len() - 1] = i16::MAX,
        3 => pcm.fill(i16::MAX),
        4 => {
            for (index, sample) in pcm.iter_mut().enumerate() {
                *sample = if index.is_multiple_of(2) {
                    i16::MIN
                } else {
                    i16::MAX
                };
            }
        }
        _ => {
            for sample in pcm.iter_mut() {
                *sample = ((random.next().unwrap() >> 16) as i16) >> (trial % 16);
            }
        }
    }
}
