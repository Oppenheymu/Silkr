use silkr_core::fixed;
use silkr_sys::oracle::dsp as sdk;

// Compile the same private DSP sources for the integration tests.
#[path = "../src/dsp"]
mod dsp {
    pub(crate) mod filter;
    pub(crate) mod math;
    pub(crate) mod sort;
    pub(crate) mod vector;
}

#[path = "dsp/filters.rs"]
mod filters;

use dsp::{math, sort, vector};

#[test]
fn nonlinear_approximations_match_sdk() {
    for input in [
        i32::MIN,
        i32::MIN + 1,
        -1,
        0,
        1,
        127,
        128,
        129,
        2047,
        2048,
        2049,
        3967,
        3968,
        3969,
        i32::MAX,
    ] {
        assert_eq!(math::lin2log(input), sdk::lin2log(input), "{input}");
        assert_eq!(math::log2lin(input), sdk::log2lin(input), "{input}");
        assert_eq!(math::sigm_q15(input), sdk::sigm_q15(input), "{input}");
    }
    for input in -193..=193 {
        assert_eq!(math::sigm_q15(input), sdk::sigm_q15(input), "{input}");
    }
    for input in -1..=3969 {
        assert_eq!(math::log2lin(input), sdk::log2lin(input), "{input}");
    }
    for input in random_words(0x129a_724b).take(4096) {
        assert_eq!(math::lin2log(input), sdk::lin2log(input), "{input}");
        assert_eq!(math::sigm_q15(input), sdk::sigm_q15(input), "{input}");
    }
}

#[test]
fn decoder_fixed_point_approximations_match_sdk() {
    use silkr_sys::oracle::decoder_core as sdk;

    let inputs = [i32::MIN, -1, 0, 1, 2, i32::MAX]
        .into_iter()
        .chain(random_words(0x31df_e504).take(4096));
    let denominators = [1, 2, i32::MAX, 1, i32::MAX, 32767]
        .into_iter()
        .chain(random_words(0x591b_4315).map(|word| (word & i32::MAX).max(1)));
    for (input, denominator) in inputs.zip(denominators) {
        assert_eq!(math::sqrt_approx(input), sdk::sqrt_approx(input));
        for q in [32, 46] {
            assert_eq!(
                math::inverse_q(denominator, q),
                sdk::inverse_q(denominator, q)
            );
        }
        let numerator = (input & i32::MAX).max(1);
        assert_eq!(
            math::divide_q(numerator, denominator, 16),
            sdk::divide_q(numerator, denominator, 16)
        );
    }
}

#[repr(align(4))]
struct AlignedPcm([i16; 513]);

#[test]
fn vector_energy_matches_sdk_for_both_alignments() {
    let mut random = random_words(0x0248_527b);
    for samples in [
        AlignedPcm([0; 513]),
        AlignedPcm([i16::MIN; 513]),
        AlignedPcm(core::array::from_fn(|i| {
            [i16::MIN, i16::MAX, -1, 3, -23][i % 5]
        })),
        AlignedPcm(core::array::from_fn(|_| random.next().unwrap() as i16)),
    ] {
        for offset in 0..=1 {
            for len in 0..=512 {
                let input = &samples.0[offset..offset + len];
                assert_eq!(
                    vector::sum_sqr_shift(input),
                    sdk::sum_sqr_shift(input),
                    "offset {offset}, length {len}"
                );
            }
        }
    }
}

#[test]
fn vector_products_peak_and_scaling_match_sdk() {
    let mut random = random_words(0x1fa3_9112);
    for len in [0, 1, 2, 3, 7, 16, 31, 320, 513] {
        let noise: Vec<_> = random.by_ref().take(len).map(|word| word as i16).collect();
        let mut pcm = vec![i16::MIN; len];
        assert_eq!(vector::array_maxabs(&pcm), sdk::array_maxabs(&pcm));
        assert_eq!(
            vector::inner_prod_aligned(&pcm, &pcm),
            sdk::inner_prod_aligned(&pcm, &pcm)
        );
        assert_eq!(
            vector::inner_prod16_aligned_64(&pcm, &pcm),
            sdk::inner_prod16_aligned_64(&pcm, &pcm)
        );
        for (i, sample) in pcm.iter_mut().enumerate() {
            *sample = [i16::MIN, i16::MAX, -1, 0, 1][i % 5];
        }
        assert_eq!(vector::array_maxabs(&noise), sdk::array_maxabs(&noise));
        assert_eq!(
            vector::inner_prod_aligned(&pcm, &noise),
            sdk::inner_prod_aligned(&pcm, &noise)
        );
        assert_eq!(
            vector::inner_prod16_aligned_64(&pcm, &noise),
            sdk::inner_prod16_aligned_64(&pcm, &noise)
        );

        let words: Vec<_> = [i32::MIN, i32::MAX, 0, -1, 1]
            .into_iter()
            .chain(random.by_ref())
            .take(len)
            .collect();
        for gain in [
            i32::MIN,
            i32::MAX,
            0,
            -1,
            1 << 16,
            1 << 26,
            random.next().unwrap(),
        ] {
            let (mut actual, mut expected) = (vec![0; len], vec![0; len]);
            vector::scale_copy_vector16(&mut actual, &pcm, gain);
            sdk::scale_copy_vector16(&mut expected, &pcm, gain);
            assert_eq!(actual, expected, "Q16 gain {gain}");

            let (mut actual, mut expected) = (words.clone(), words.clone());
            vector::scale_vector32_q26_lshift_18(&mut actual, gain);
            sdk::scale_vector32_q26_lshift_18(&mut expected, gain);
            assert_eq!(actual, expected, "Q26 gain {gain}");
        }
    }
}

#[test]
fn insertion_sorts_match_sdk_values_and_indices() {
    let mut random = random_words(0x034d_123a);
    for len in [0, 1, 2, 3, 7, 19, 32, 67] {
        let words: Vec<_> = (0..len)
            .map(|i| match i % 7 {
                0 => i32::MAX,
                1 => i32::MIN,
                2 => i32::MAX,
                3 => i32::MIN,
                _ => random.next().unwrap(),
            })
            .collect();
        let halfwords: Vec<_> = words.iter().map(|&word| (word >> 16) as i16).collect();
        for count in 0..=len {
            let (mut indices, mut sdk_indices) = (vec![usize::MAX; count], vec![-1; count]);
            let (mut actual, mut expected) = (words.clone(), words.clone());
            sort::insertion_sort_increasing(&mut actual, &mut indices);
            sdk::insertion_sort_increasing(&mut expected, &mut sdk_indices);
            assert_eq!(actual, expected, "increasing prefix {count}");
            assert!(
                indices
                    .iter()
                    .copied()
                    .eq(sdk_indices.iter().map(|&i| i as usize))
            );

            indices.fill(usize::MAX);
            sdk_indices.fill(-1);
            let (mut actual, mut expected) = (halfwords.clone(), halfwords.clone());
            sort::insertion_sort_decreasing_int16(&mut actual, &mut indices);
            sdk::insertion_sort_decreasing_int16(&mut expected, &mut sdk_indices);
            assert_eq!(actual, expected, "decreasing prefix {count}");
            assert!(
                indices
                    .iter()
                    .copied()
                    .eq(sdk_indices.iter().map(|&i| i as usize))
            );
        }

        let (mut actual, mut expected) = (words.clone(), words);
        sort::insertion_sort_increasing_all_values(&mut actual);
        sdk::insertion_sort_increasing_all_values(&mut expected);
        assert_eq!(actual, expected, "full sort length {len}");
    }
}

fn random_words(seed: i32) -> impl Iterator<Item = i32> {
    core::iter::successors(Some(seed), |&word| Some(fixed::rand32(word))).skip(1)
}
