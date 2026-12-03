use super::{
    InternalSampleRate, LTP_ORDER, MAX_LPC_ORDER, NB_SUBFR, NsqState, RATES, assert_samples,
    assert_state, frame_control, frame_length, lpc_order, pcm_frame, random, sdk, stream_control,
};
use alloc::{vec, vec::Vec};
use silkr_oracle::oracle::{pred_enc, shaping};

#[test]
fn delayed_nsq_matches_sdk_across_bitrates_and_continuous_frames() {
    const FRAMES: usize = 24;
    let cases = RATES.into_iter().zip([
        [6000, 20000],
        [10000, 27000],
        [14000, 38000],
        [25000, 64000],
    ]);
    for (rate, bitrates) in cases {
        let frame = frame_length(rate);
        let rate_khz = rate.hz() as usize / 1000;
        let pcm = stream_pcm(rate, FRAMES);
        for (complexity, paths) in [(1, 2), (2, 4)] {
            let shaping_settings = shaping::Settings {
                rate_khz: rate_khz as i32,
                complexity,
            };
            for bitrate in bitrates {
                let mut state = NsqState::default();
                let mut reference = sdk::State::default();
                let mut shaping_history = shaping::History::default();
                let mut prefilter = shaping::Prefilter::default();
                let mut prediction_history = pred_enc::History::default();
                let mut gain_index = 0;
                let mut residual = vec![0; 2 * frame + 2 * rate_khz];
                let mut weighted = vec![0; frame];
                let mut types = [false; 2];
                let mut changed_seed = false;

                for index in 0..FRAMES {
                    let start = index * frame;
                    let window = &pcm[start..start + 2 * frame + 5 * rate_khz];
                    let (shaping_input, layout) =
                        shaping::prepare(window, &mut residual[..frame], shaping_settings, bitrate);
                    let lookahead = layout.lookahead as usize;
                    let current = start + frame;
                    let shaping = shaping::run(
                        &pcm[current - lookahead..current + frame + lookahead],
                        &residual[..frame],
                        &mut weighted,
                        shaping_settings,
                        &shaping_input,
                        &mut shaping_history,
                        &mut prefilter,
                    );
                    let settings = pred_enc::Settings {
                        rate_khz: rate_khz as i32,
                        complexity,
                        packet_size_ms: 20,
                        packet_loss: 0,
                        frames_in_packet: 0,
                        first_frame: i32::from(index == 0),
                    };
                    let analysis = pred_enc::prepare(window, &mut residual, bitrate, settings);
                    assert_eq!(analysis.signal, shaping_input.signal);
                    assert_eq!(analysis.pitch_lags, shaping_input.lags);
                    let analysis = pred_enc::Input {
                        gains_q16: shaping.gains_q16,
                        sparseness_q8: shaping.sparseness_q8,
                        current_snr_q7: shaping.current_snr_db_q7,
                        input_quality_q14: shaping.input_quality_q14,
                        coding_quality_q14: shaping.coding_quality_q14,
                        quant_offset: shaping.quant_offset,
                        ..analysis
                    };
                    let prediction = pred_enc::find_pred_coefs(
                        &window[..2 * frame],
                        &residual[..2 * frame],
                        bitrate,
                        settings,
                        &analysis,
                        &mut prediction_history,
                    );
                    let gains =
                        pred_enc::process_gains(settings, &analysis, &prediction, &mut gain_index);
                    let control = sdk::Control {
                        signal: analysis.signal,
                        seed: (index % 4) as i32,
                        quant_offset: gains.quant_offset,
                        nlsf_interp_q2: prediction.interpolation_q2,
                        pitch_lags: analysis.pitch_lags,
                        prediction_order: lpc_order(rate) as i32,
                        shaping_order: layout.order,
                        prediction_q12: prediction.lpc_q12,
                        ltp_q14: prediction.ltp_q14,
                        ar_q13: shaping.synthesis_ar_q13,
                        harmonic_gain_q14: shaping.harmonic_shape_gain_q14,
                        tilt_q14: shaping.tilt_q14,
                        lf_shaping_q14: shaping.lf_shaping_q14,
                        gains_q16: gains.gains_q16,
                        lambda_q10: gains.lambda_q10,
                        ltp_scale_q14: prediction.scale_q14,
                    };
                    let case = (rate, bitrate, paths, index, control.signal);
                    let seed = compare(
                        &weighted,
                        &control,
                        &mut state,
                        &mut reference,
                        (paths, layout.warping_q16),
                        &case,
                    );
                    types[control.signal as usize] = true;
                    changed_seed |= seed != control.seed;
                }
                assert_eq!(types, [true; 2], "{rate:?}, {paths}, {bitrate}");
                assert!(changed_seed, "{rate:?}, {paths}, {bitrate}");
            }
        }
    }
}

#[test]
fn delayed_nsq_matches_sdk_at_delay_gain_and_sample_boundaries() {
    for rate in RATES {
        let frame = frame_length(rate);
        let largest_lag = frame - lpc_order(rate) - LTP_ORDER / 2;
        for paths in [2, 4] {
            for warping_q16 in [0, i32::from(i16::MAX)] {
                let mut state = NsqState {
                    seed: 0x235a_66bf,
                    ..Default::default()
                };
                let mut reference = sdk::State {
                    seed: state.seed,
                    ..Default::default()
                };
                let mut random_seed = 0x1360_8f43;
                for (index, lag) in [0, 3, 0, 4, 0, largest_lag, 0].into_iter().enumerate() {
                    let mut input = pcm_frame(rate, index, &mut random_seed);
                    for (position, sample) in input.iter_mut().step_by(3).enumerate() {
                        *sample = [i16::MIN, i16::MAX, 0, -1, 1][position % 5];
                    }
                    let mut control =
                        stream_control(rate, MAX_LPC_ORDER as i32, index, &mut random_seed);
                    control.pitch_lags = [lag as i32; NB_SUBFR];
                    control.gains_q16 = [0, i32::MAX, 1, 4 << 16];
                    control.lambda_q10 = if index.is_multiple_of(2) { 0 } else { 2048 };
                    control.harmonic_gain_q14 = [0, 65535, 32768, 1];
                    control.lf_shaping_q14 = [i32::MIN, i32::MAX, 0x7fff_8000, 0];
                    let case = (rate, paths, warping_q16, index, lag);
                    compare(
                        &input,
                        &control,
                        &mut state,
                        &mut reference,
                        (paths, warping_q16),
                        &case,
                    );
                }
            }
        }
    }
}

fn compare(
    input: &[i16],
    control: &sdk::Control,
    state: &mut NsqState,
    reference: &mut sdk::State,
    (paths, warping_q16): (usize, i32),
    case: &impl core::fmt::Debug,
) -> i32 {
    let mut expected = vec![i8::MIN; input.len()];
    let expected_seed =
        sdk::nsq_del_dec(reference, control, input, &mut expected, paths, warping_q16);
    let mut actual = vec![i8::MAX; input.len()];
    let seed = state.nsq_del_dec(
        input,
        &mut actual,
        &frame_control(control),
        paths,
        warping_q16,
    );
    assert_eq!(seed, expected_seed, "{case:?}: winning initial seed");
    assert_samples(&actual, &expected, "pulses", case);
    assert_state(state, reference, case);
    seed
}

fn stream_pcm(rate: InternalSampleRate, frames: usize) -> Vec<i16> {
    let frame = frame_length(rate);
    let mut seed = 0x7151_48b6;
    (0..(frames + 1) * frame + 5 * (rate.hz() as usize / 1000))
        .map(|index| {
            let phase = core::f64::consts::TAU * 143.0 * index as f64 / f64::from(rate.hz());
            match index / frame % 8 {
                0..=3 => (14000.0 * phase.sin() + 3500.0 * (2.0 * phase).sin()) as i16,
                4 => 0,
                5 => (random(&mut seed) >> 16) as i16,
                6 => [i16::MIN, i16::MAX][index % 2],
                _ => (random(&mut seed) >> 24) as i16,
            }
        })
        .collect()
}
