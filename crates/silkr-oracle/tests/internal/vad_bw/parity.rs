use crate::InternalSampleRate;
use silkr_oracle::oracle::vad_bw as sdk;

use crate::codec::define::MAX_FRAME_LENGTH;
use crate::encoder::bandwidth::{
    control::{BandwidthSettings, BandwidthState},
    detect::DetectSwbState,
    high_pass::HpState,
    low_pass::Transition,
};
use crate::encoder::vad::{VadOutput, VadState};

#[track_caller]
pub(super) fn voice_activity(vad: &mut VadState, sdk: &mut sdk::Vad, input: &[i16]) -> VadOutput {
    let actual = vad.analyze(input);
    let expected = sdk.analyze(input);
    let frame = vad.frame_count;
    assert_eq!(
        actual.speech_activity_q8, expected.speech_activity_q8,
        "VAD frame {frame}"
    );
    assert_eq!(actual.snr_db_q7, expected.snr_db_q7, "VAD frame {frame}");
    assert_eq!(
        actual.quality_q15, expected.quality_q15,
        "VAD frame {frame}"
    );
    assert_eq!(actual.tilt_q15, expected.tilt_q15, "VAD frame {frame}");
    let state = sdk.snapshot();
    assert_eq!(
        sdk::VadSnapshot {
            analysis: vad.analysis,
            previous_subframe_energy: vad.previous_subframe_energy,
            smoothed_ratio_q8: vad.smoothed_ratio_q8,
            differentiator: vad.differentiator,
            noise_level: vad.noise_level,
            inverse_noise_level: vad.inverse_noise_level,
            noise_bias: vad.noise_bias,
            frame_count: vad.frame_count,
        },
        *state,
        "VAD state after frame {frame}",
    );
    actual
}

#[track_caller]
pub(super) fn high_pass(
    hp: &mut HpState,
    sdk: &mut sdk::HighPass,
    input: &[i16],
    rate: InternalSampleRate,
    voiced_lag: Option<i16>,
    vad: &VadOutput,
) -> ([i16; MAX_FRAME_LENGTH], i32) {
    let mut actual = [0; MAX_FRAME_LENGTH];
    let mut expected = [0; MAX_FRAME_LENGTH];
    let cutoff = hp.filter(
        input,
        &mut actual[..input.len()],
        rate,
        voiced_lag,
        vad.speech_activity_q8,
        vad.quality_q15[0],
    );
    let c_cutoff = sdk.filter(
        input,
        &mut expected[..input.len()],
        rate.hz() as i32 / 1000,
        voiced_lag,
        vad.speech_activity_q8,
        vad.quality_q15[0],
    );
    assert_eq!(cutoff, c_cutoff, "HP cutoff at {rate:?}");
    compare_pcm(&actual[..input.len()], &expected[..input.len()]);
    assert_eq!(
        sdk::HpSnapshot {
            smooth_q15: hp.smooth_q15,
            delay: hp.delay
        },
        *sdk.snapshot(),
        "HP state at {rate:?}",
    );
    (actual, cutoff)
}

#[track_caller]
pub(super) fn select_rate(
    bw: &mut BandwidthState,
    sdk: &mut sdk::Bandwidth,
    settings: BandwidthSettings,
) -> InternalSampleRate {
    let selected = bw.select_rate(settings);
    let expected = sdk.select_rate(sdk::BandwidthSettings {
        rate_khz: settings
            .current_rate
            .map_or(0, |rate| rate.hz() as i32 / 1000),
        api_rate_hz: settings.api_rate.hz() as i32,
        max_rate_khz: settings.max_internal_rate.hz() as i32 / 1000,
        target_bps: settings.target.bps() as i32,
        packet_size_ms: settings.packet_size_ms,
        voice_active: i32::from(settings.voice_active),
        wideband: i32::from(settings.wideband_detected),
    });
    assert_eq!(selected.hz() as i32, expected * 1000);
    compare_bandwidth(bw, sdk);
    if settings.current_rate != Some(selected) {
        bw.lp.reset_for_rate_change();
        sdk.reset_for_rate_change();
        compare_bandwidth(bw, sdk);
    }
    selected
}

#[track_caller]
pub(super) fn low_pass(bw: &mut BandwidthState, sdk: &mut sdk::Bandwidth, input: &[i16]) {
    let mut actual = [0; MAX_FRAME_LENGTH];
    let mut expected = [0; MAX_FRAME_LENGTH];
    let actual = &mut actual[..input.len()];
    let expected = &mut expected[..input.len()];
    bw.lp.filter(input, actual);
    sdk.filter(input, expected);
    compare_pcm(actual, expected);
    compare_bandwidth(bw, sdk);
}

#[track_caller]
fn compare_bandwidth(bw: &BandwidthState, sdk: &sdk::Bandwidth) {
    assert_eq!(
        sdk::BandwidthSnapshot {
            bitrate_diff: bw.bitrate_diff,
            delay: bw.lp.delay,
            frame: bw.lp.frame,
            mode: i32::from(bw.lp.mode == Transition::Up),
        },
        *sdk.snapshot(),
    );
}

#[track_caller]
pub(super) fn detect(state: &mut DetectSwbState, sdk: &mut sdk::SwbDetector, input: &[i16]) {
    state.detect(input);
    sdk.detect(input);
    compare_swb(state, sdk);
}

#[track_caller]
pub(super) fn activity(state: &mut DetectSwbState, sdk: &mut sdk::SwbDetector, activity_q8: i32) {
    state.record_activity(activity_q8);
    sdk.record_activity(activity_q8);
    compare_swb(state, sdk);
}

#[track_caller]
fn compare_swb(state: &DetectSwbState, sdk: &sdk::SwbDetector) {
    assert_eq!(
        sdk::SwbSnapshot {
            delay: state.delay,
            consecutive_samples: state.consecutive_samples,
            active_speech_ms: state.active_speech_ms,
            superwideband: i32::from(state.superwideband),
            wideband: i32::from(state.wideband),
        },
        *sdk.snapshot(),
    );
}

#[track_caller]
fn compare_pcm(actual: &[i16], expected: &[i16]) {
    for (index, (&actual, &expected)) in actual.iter().zip(expected).enumerate() {
        assert_eq!(actual, expected, "PCM sample {index}");
    }
}
