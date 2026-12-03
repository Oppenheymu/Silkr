use silkr_core::{BitRate, InternalSampleRate, SampleRate, fixed, tables};
use silkr_sys::oracle::vad_bw as sdk;

#[path = "../src/encoder/bandwidth/mod.rs"]
mod bandwidth;
#[expect(
    dead_code,
    reason = "the front end consumes a subset of codec definitions"
)]
#[path = "../src/codec/mod.rs"]
mod codec;
#[expect(dead_code, reason = "the front end consumes a subset of DSP stages")]
#[path = "../src/dsp/mod.rs"]
mod dsp;
#[path = "vad_bw/parity.rs"]
mod parity;
#[path = "vad_bw/control.rs"]
mod rate_control;
#[path = "../src/encoder/vad/mod.rs"]
mod vad;

use bandwidth::{
    control::{BandwidthSettings, BandwidthState},
    detect::DetectSwbState,
    high_pass::HpState,
    low_pass::Transition,
};
use codec::define::{MAX_FRAME_LENGTH, frame_length};
use parity::{activity, detect, high_pass, low_pass, select_rate, voice_activity};
use vad::VadState;

const RATES: [InternalSampleRate; 4] = [
    InternalSampleRate::Hz8000,
    InternalSampleRate::Hz12000,
    InternalSampleRate::Hz16000,
    InternalSampleRate::Hz24000,
];

#[test]
fn continuous_pcm_matches_activity_filters_and_both_rate_transitions() {
    let (mut vad, mut c_vad) = (VadState::default(), sdk::Vad::default());
    let (mut hp, mut c_hp) = (HpState::default(), sdk::HighPass::default());
    let (mut bw, mut c_bw) = (BandwidthState::default(), sdk::Bandwidth::default());
    let (mut swb, mut c_swb) = (DetectSwbState::default(), sdk::SwbDetector::default());
    let mut rate = None;
    let mut previous_activity = 0;
    let mut voiced_lag = None;
    let mut rate_changes = Vec::new();
    let mut saw_completed_up = false;
    let mut saw_active_speech = false;
    let mut swb_frame = None;

    for frame in 0..640 {
        let bitrate = if (45..270).contains(&frame) {
            5000
        } else {
            36000
        };
        let next = select_rate(
            &mut bw,
            &mut c_bw,
            BandwidthSettings {
                current_rate: rate,
                api_rate: SampleRate::Hz24000,
                max_internal_rate: InternalSampleRate::Hz24000,
                target: bitrate.try_into().unwrap(),
                packet_size_ms: 20,
                voice_active: previous_activity >= 26,
                wideband_detected: swb.wideband,
            },
        );
        if rate != Some(next) {
            rate_changes.push((frame, next));
            rate = Some(next);
            voiced_lag = None;
        }
        saw_completed_up |= bw.lp.mode == Transition::Up && bw.lp.frame == 0;

        let api_pcm = stream_pcm(frame, SampleRate::Hz24000.hz());
        if !swb.superwideband && !swb.wideband {
            detect(&mut swb, &mut c_swb, &api_pcm);
            if swb.superwideband {
                swb_frame = Some(frame);
            }
        }

        let pcm = stream_pcm(frame, next.hz());
        let vad_out = voice_activity(&mut vad, &mut c_vad, &pcm);
        previous_activity = vad_out.speech_activity_q8;
        if (12..45).contains(&frame) {
            saw_active_speech |= previous_activity > 179;
        }
        if frame < 12 || (60..240).contains(&frame) {
            assert!(previous_activity < 26, "silence at frame {frame}");
        }
        let (filtered, _) = high_pass(&mut hp, &mut c_hp, &pcm, next, voiced_lag, &vad_out);
        low_pass(&mut bw, &mut c_bw, &filtered[..pcm.len()]);
        voiced_lag = (previous_activity >= 26 && (12..45).contains(&frame))
            .then_some((next.hz() / 125) as i16);
        activity(&mut swb, &mut c_swb, previous_activity);
    }

    assert_eq!(
        rate_changes
            .iter()
            .map(|&(_, rate)| rate)
            .collect::<Vec<_>>(),
        [
            InternalSampleRate::Hz24000,
            InternalSampleRate::Hz16000,
            InternalSampleRate::Hz24000
        ],
    );
    assert!(saw_completed_up);
    assert!(saw_active_speech);
    assert!(swb_frame.is_some_and(|frame| frame >= 550));
    assert!(!swb.wideband);
}

#[test]
fn fixed_seed_and_pcm_extremes_match_at_all_internal_rates() {
    let mut seed = 0x6e72_94ab;
    let mut seen_cutoffs = [false; 151];
    for rate in RATES {
        let (mut vad, mut c_vad) = (VadState::default(), sdk::Vad::default());
        let (mut hp, mut c_hp) = (HpState::default(), sdk::HighPass::default());
        let len = frame_length(rate);
        let mut pcm = [0; MAX_FRAME_LENGTH];
        for frame in 0..1050 {
            for (index, sample) in pcm[..len].iter_mut().enumerate() {
                seed = fixed::rand32(seed);
                *sample = match frame % 16 {
                    0 => i16::MIN,
                    1 => i16::MAX,
                    2 => [i16::MIN, i16::MAX][index % 2],
                    3 => i16::from(index == 0),
                    4 => 0,
                    _ => (seed >> 16) as i16,
                };
            }
            let mut vad_out = voice_activity(&mut vad, &mut c_vad, &pcm[..len]);
            let khz = (rate.hz() / 1000) as i16;
            let (lag, quality) = match frame / 350 {
                0 => (Some(3 * khz), 0),
                1 => (Some(18 * khz), i32::from(i16::MAX)),
                _ => (None, vad_out.quality_q15[0]),
            };
            vad_out.quality_q15[0] = quality;
            let (_, cutoff) = high_pass(&mut hp, &mut c_hp, &pcm[..len], rate, lag, &vad_out);
            seen_cutoffs[cutoff as usize] = true;
        }
    }
    assert!(seen_cutoffs[80] && seen_cutoffs[150]);
}

#[test]
fn wideband_detection_matches_strict_activity_and_full_chunk_counting() {
    let pcm = stream_pcm(20, SampleRate::Hz24000.hz());
    let (mut swb, mut c_swb) = (DetectSwbState::default(), sdk::SwbDetector::default());
    for _ in 0..760 {
        activity(&mut swb, &mut c_swb, 179);
    }
    assert_eq!(swb.active_speech_ms, 0);
    for _ in 0..750 {
        activity(&mut swb, &mut c_swb, 180);
    }
    detect(&mut swb, &mut c_swb, &pcm);
    assert!(!swb.wideband);
    activity(&mut swb, &mut c_swb, 180);
    detect(&mut swb, &mut c_swb, &pcm);
    assert!(swb.wideband && !swb.superwideband);

    let (mut swb, mut c_swb) = (DetectSwbState::default(), sdk::SwbDetector::default());
    let high = [i16::MIN, i16::MAX].repeat(MAX_FRAME_LENGTH);
    for _ in 0..7 {
        detect(&mut swb, &mut c_swb, &high);
    }
    detect(&mut swb, &mut c_swb, &high[..MAX_FRAME_LENGTH]);
    assert_eq!(swb.consecutive_samples, 7200);
    assert!(!swb.superwideband);
    detect(&mut swb, &mut c_swb, &high);
    assert!(swb.superwideband);
    for _ in 0..12 {
        detect(&mut swb, &mut c_swb, &[0; MAX_FRAME_LENGTH * 2]);
    }
    assert_eq!(swb.consecutive_samples, 0);
    assert!(swb.superwideband);
}

fn stream_pcm(frame: usize, rate: u32) -> Vec<i16> {
    let len = rate as usize / 50;
    (0..len)
        .map(|sample| {
            let time = (frame * len + sample) as f64 / f64::from(rate);
            let sample = if (12..45).contains(&frame) {
                let phase = core::f64::consts::TAU * 125.0 * time;
                let envelope = ((time - 0.24) * 40.0)
                    .min((0.9 - time) * 40.0)
                    .clamp(0.0, 1.0);
                envelope
                    * (12000.0 * phase.sin()
                        + 4200.0 * (3.0 * phase).sin()
                        + 2800.0 * (11.0 * phase).sin())
            } else if frame >= 550 {
                let time = time - 11.0;
                18000.0 * (core::f64::consts::TAU * (8200.0 * time + 900.0 * time * time)).sin()
            } else {
                0.0
            };
            sample as i16
        })
        .collect()
}
