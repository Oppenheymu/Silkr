use silkr_core::{
    InternalSampleRate, fixed,
    tables::{self, ltp::GAIN_VECTORS_Q14, misc::LTP_SCALES_Q14},
};
use silkr_sys::oracle::nsq as sdk;

#[expect(
    dead_code,
    reason = "NSQ uses only the codec frame limits and signal type"
)]
#[path = "../src/codec/mod.rs"]
mod codec;
#[expect(
    dead_code,
    reason = "NSQ uses only prediction, MA filtering, and gain scaling"
)]
#[path = "../src/dsp/mod.rs"]
mod dsp;
#[path = "../src/encoder/nsq/mod.rs"]
mod nsq;

use codec::{
    define::{LTP_ORDER, MAX_LPC_ORDER, NB_SUBFR, frame_length, lpc_order},
    state::SignalType,
};
use nsq::{FrameControl, NsqState};

#[path = "nsq/del_dec.rs"]
mod del_dec;

const RATES: [InternalSampleRate; 4] = [
    InternalSampleRate::Hz8000,
    InternalSampleRate::Hz12000,
    InternalSampleRate::Hz16000,
    InternalSampleRate::Hz24000,
];

#[test]
fn continuous_nsq_matches_sdk_pulses_pcm_and_history() {
    for rate in RATES {
        let frame = frame_length(rate);
        for shaping_order in [8, 12, 16] {
            let mut state = NsqState {
                previous_lag: 100,
                ..Default::default()
            };
            let mut reference = sdk::State {
                previous_lag: 100,
                ..Default::default()
            };
            let mut seed = 0x71d5_64ab;
            let mut active_tap_counts = [false; LTP_ORDER + 1];
            for index in 0..48 {
                let input = pcm_frame(rate, index, &mut seed);
                let control = stream_control(rate, shaping_order, index, &mut seed);
                if control.signal == 0 {
                    for taps in control.ltp_q14 {
                        active_tap_counts[taps.iter().filter(|&&tap| tap != 0).count()] = true;
                    }
                }
                let case = (rate, shaping_order, index);
                compare_frame(&input, &control, &mut state, &mut reference, case);
                assert_eq!(
                    &state.reconstructed[..frame],
                    &state.reconstructed[frame..2 * frame]
                );
                assert_eq!(
                    &state.ltp_shaping_q10[..frame],
                    &state.ltp_shaping_q10[frame..2 * frame]
                );
                let rewhitens_midframe = control.signal == 0 && control.nlsf_interp_q2 < 4;
                assert_eq!(
                    state.ltp_index,
                    if rewhitens_midframe {
                        frame + frame / 2
                    } else {
                        2 * frame
                    }
                );
                assert_eq!(state.shaping_index, 2 * frame);
            }
            for count in [1, 3, 5] {
                assert!(
                    active_tap_counts[count],
                    "{rate:?}, {shaping_order}, {count}"
                );
            }
        }
    }
}

#[test]
fn nsq_matches_sdk_at_pitch_gain_and_sample_boundaries() {
    for rate in RATES {
        let frame = frame_length(rate);
        let order = lpc_order(rate);
        let mut state = NsqState::default();
        let mut reference = sdk::State::default();
        let mut seed = 0x1360_8f43;
        for (index, lag) in [0, LTP_ORDER / 2 + 1, 0, frame - order - LTP_ORDER / 2]
            .into_iter()
            .enumerate()
        {
            let input: Vec<_> = (0..frame)
                .map(|i| [i16::MIN, i16::MAX, 0, -1, 1][i % 5])
                .collect();
            let mut control = stream_control(rate, MAX_LPC_ORDER as i32, index, &mut seed);
            control.pitch_lags = [lag as i32; NB_SUBFR];
            control.gains_q16 = [0, i32::MAX, 1, 4 << 16];
            control.lambda_q10 = if index.is_multiple_of(2) { 0 } else { 2048 };
            control.harmonic_gain_q14 = [0, 65535, 32768, 1];
            control.lf_shaping_q14 = [i32::MIN, i32::MAX, 0x7fff_8000, 0];
            let pulses = compare_frame(
                &input,
                &control,
                &mut state,
                &mut reference,
                (rate, control.shaping_order, index),
            );
            let pulse_limit = (64 - (control.lambda_q10 >> 11)) as i8;
            assert!(pulses.contains(&-pulse_limit), "{rate:?}, {index}");
            assert!(pulses.contains(&pulse_limit), "{rate:?}, {index}");
        }
    }
}

fn compare_frame(
    input: &[i16],
    control: &sdk::Control,
    state: &mut NsqState,
    reference: &mut sdk::State,
    case: (InternalSampleRate, i32, usize),
) -> Vec<i8> {
    let mut expected = vec![0; input.len()];
    sdk::run(reference, control, input, &mut expected);

    let mut actual = vec![0; input.len()];
    state.nsq(input, &mut actual, &frame_control(control));
    assert_samples(&actual, &expected, "pulses", &case);
    assert_state(state, reference, &case);
    actual
}

fn frame_control(control: &sdk::Control) -> FrameControl<'_> {
    FrameControl {
        signal: if control.signal == 0 {
            SignalType::Voiced
        } else {
            SignalType::Unvoiced
        },
        seed: control.seed,
        quant_offset: control.quant_offset != 0,
        nlsf_interp_q2: control.nlsf_interp_q2 as usize,
        pitch_lags: control.pitch_lags.map(|lag| lag as usize),
        prediction_order: control.prediction_order as usize,
        shaping_order: control.shaping_order as usize,
        prediction_q12: &control.prediction_q12,
        ltp_q14: &control.ltp_q14,
        ar_q13: &control.ar_q13,
        harmonic_gain_q14: &control.harmonic_gain_q14,
        tilt_q14: &control.tilt_q14,
        lf_shaping_q14: &control.lf_shaping_q14,
        gains_q16: &control.gains_q16,
        lambda_q10: control.lambda_q10,
        ltp_scale_q14: control.ltp_scale_q14,
    }
}

fn assert_state(state: &NsqState, reference: &sdk::State, case: &impl core::fmt::Debug) {
    assert_samples(
        &state.reconstructed,
        &reference.reconstructed,
        "reconstructed PCM",
        case,
    );
    assert_samples(
        &state.ltp_shaping_q10,
        &reference.ltp_shaping_q10,
        "LTP shaping",
        case,
    );
    assert_samples(&state.lpc_q14, &reference.lpc_q14, "LPC history", case);
    assert_samples(&state.ar_q14, &reference.ar_q14, "AR shaping", case);
    assert_eq!(state.lf_ar_q12, reference.lf_ar_q12, "{case:?}: LF shaping");
    assert_eq!(
        state.previous_lag, reference.previous_lag as usize,
        "{case:?}: lag"
    );
    assert_eq!(
        state.ltp_index, reference.ltp_index as usize,
        "{case:?}: LTP index"
    );
    assert_eq!(
        state.shaping_index, reference.shaping_index as usize,
        "{case:?}: shaping index"
    );
    assert_eq!(state.seed, reference.seed, "{case:?}: dither seed");
    assert_eq!(
        state.previous_inverse_gain_q16, reference.previous_inverse_gain_q16,
        "{case:?}: inverse gain"
    );
    assert_eq!(
        state.rewhitened,
        reference.rewhitened != 0,
        "{case:?}: rewhitening flag"
    );
}

fn assert_samples<T: Eq + core::fmt::Debug>(
    actual: &[T],
    expected: &[T],
    field: &str,
    case: &impl core::fmt::Debug,
) {
    assert_eq!(actual.len(), expected.len());
    for (index, (actual, expected)) in actual.iter().zip(expected).enumerate() {
        assert_eq!(actual, expected, "{case:?}: {field}[{index}]");
    }
}

fn stream_control(
    rate: InternalSampleRate,
    shaping_order: i32,
    index: usize,
    seed: &mut i32,
) -> sdk::Control {
    let voiced = index % 2 == 1;
    let rate_khz = rate.hz() as i32 / 1000;
    let pitch_lags = if voiced {
        let base = 2 * rate_khz + (index % 13) as i32 * rate_khz;
        [base, base + 2, base + 3, base - 1]
    } else {
        [0; NB_SUBFR]
    };
    let ltp_q14 = core::array::from_fn(|subframe| {
        let codebook = GAIN_VECTORS_Q14[(index + subframe) % GAIN_VECTORS_Q14.len()];
        let mut taps = codebook[(random(seed) as u32 as usize) % codebook.len()];
        let active_radius = (index + subframe) % 3;
        for (tap, coefficient) in taps.iter_mut().enumerate() {
            if tap.abs_diff(LTP_ORDER / 2) > active_radius {
                *coefficient = 0;
            }
        }
        taps
    });
    let gain = (1 + (index % 49) as i32) << 16;
    sdk::Control {
        signal: i32::from(!voiced),
        pitch_lags,
        prediction_order: lpc_order(rate) as i32,
        shaping_order,
        ltp_q14,
        prediction_q12: core::array::from_fn(|_| {
            core::array::from_fn(|_| (random(seed) >> 24) as i16)
        }),
        ar_q13: core::array::from_fn(|_| core::array::from_fn(|_| (random(seed) >> 23) as i16)),
        harmonic_gain_q14: core::array::from_fn(|_| (random(seed) >> 19) & 8191),
        tilt_q14: core::array::from_fn(|_| random(seed) >> 20),
        lf_shaping_q14: core::array::from_fn(|_| {
            let low = (random(seed) >> 21) as u16;
            let high = random(seed) >> 21;
            (high << 16) | i32::from(low)
        }),
        gains_q16: [4 * gain, gain, gain, 16 * gain],
        ltp_scale_q14: i32::from(LTP_SCALES_Q14[index % LTP_SCALES_Q14.len()]),
        lambda_q10: ((random(seed) as u32 >> 16) % 1536) as i32,
        quant_offset: ((index / 2) % 2) as i32,
        nlsf_interp_q2: (index % 5) as i32,
        seed: ((index / 2) % 4) as i32,
    }
}

fn pcm_frame(rate: InternalSampleRate, index: usize, seed: &mut i32) -> Vec<i16> {
    let frame = frame_length(rate);
    (0..frame)
        .map(|sample| match index % 6 {
            0 => 0,
            1 | 3 => {
                let phase = core::f64::consts::TAU * 127.0 * (index * frame + sample) as f64
                    / f64::from(rate.hz());
                (14000.0 * phase.sin() + 3500.0 * (2.0 * phase).sin()) as i16
            }
            2 => (random(seed) >> 16) as i16,
            4 if sample % 2 == 0 => i16::MIN,
            4 => i16::MAX,
            _ => (random(seed) >> 28) as i16,
        })
        .collect()
}

fn random(seed: &mut i32) -> i32 {
    *seed = fixed::rand32(*seed);
    *seed
}
