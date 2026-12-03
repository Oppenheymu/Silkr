use crate::{InternalSampleRate, SampleRate};
use silkr_oracle::oracle::vad_bw as sdk;

use super::{
    RATES,
    parity::{low_pass, select_rate},
    stream_pcm,
};
use crate::codec::define::frame_length;
use crate::encoder::bandwidth::{
    control::{BandwidthSettings, BandwidthState},
    low_pass::Transition,
};

#[test]
fn bandwidth_matches_bitrate_boundaries_and_external_rate_caps() {
    for api_rate in [
        SampleRate::Hz8000,
        SampleRate::Hz12000,
        SampleRate::Hz16000,
        SampleRate::Hz24000,
        SampleRate::Hz32000,
        SampleRate::Hz44100,
        SampleRate::Hz48000,
    ] {
        for max_internal_rate in RATES {
            for current_rate in [
                None,
                Some(RATES[0]),
                Some(RATES[1]),
                Some(RATES[2]),
                Some(RATES[3]),
            ] {
                for target in [
                    5000, 9999, 10000, 13999, 14000, 17999, 18000, 24999, 25000, 29999, 30000,
                    100000,
                ] {
                    for wideband_detected in [false, true] {
                        let (mut bw, mut c_bw) =
                            (BandwidthState::default(), sdk::Bandwidth::default());
                        let next = select_rate(
                            &mut bw,
                            &mut c_bw,
                            BandwidthSettings {
                                current_rate,
                                api_rate,
                                max_internal_rate,
                                target: target.try_into().unwrap(),
                                packet_size_ms: 100,
                                voice_active: false,
                                wideband_detected,
                            },
                        );
                        assert!(next.hz() <= api_rate.hz().min(max_internal_rate.hz()));
                        if current_rate == Some(InternalSampleRate::Hz24000)
                            && api_rate.hz() >= 24000
                            && max_internal_rate.hz() == 24000
                            && wideband_detected
                        {
                            assert_eq!(bw.lp.frame, 1);
                            assert_eq!(bw.lp.mode, Transition::Down);
                            let pcm = [i16::MIN, i16::MAX].repeat(frame_length(next) / 2);
                            low_pass(&mut bw, &mut c_bw, &pcm);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn active_voice_defers_wideband_downswitch_and_transition_cleanup() {
    use InternalSampleRate::{Hz16000, Hz24000};

    let (mut bw, mut c_bw) = (BandwidthState::default(), sdk::Bandwidth::default());
    let mut settings = BandwidthSettings {
        current_rate: Some(Hz24000),
        api_rate: SampleRate::Hz24000,
        max_internal_rate: Hz24000,
        target: 36000.try_into().unwrap(),
        packet_size_ms: 20,
        voice_active: true,
        wideband_detected: true,
    };
    assert_eq!(select_rate(&mut bw, &mut c_bw, settings), Hz24000);
    assert_eq!(bw.lp.frame, 0);
    settings.voice_active = false;
    assert_eq!(select_rate(&mut bw, &mut c_bw, settings), Hz24000);
    assert_eq!(bw.lp.frame, 1);
    settings.voice_active = true;
    let pcm = stream_pcm(20, Hz24000.hz());
    for _ in 0..130 {
        low_pass(&mut bw, &mut c_bw, &pcm);
        assert_eq!(select_rate(&mut bw, &mut c_bw, settings), Hz24000);
    }
    assert_eq!(bw.lp.frame, 128);
    settings.voice_active = false;
    assert_eq!(select_rate(&mut bw, &mut c_bw, settings), Hz16000);
    settings.current_rate = Some(Hz16000);
    assert_eq!(select_rate(&mut bw, &mut c_bw, settings), Hz16000);

    settings.wideband_detected = false;
    assert_eq!(select_rate(&mut bw, &mut c_bw, settings), Hz24000);
    settings.current_rate = Some(Hz24000);
    settings.voice_active = true;
    for _ in 0..258 {
        low_pass(&mut bw, &mut c_bw, &pcm);
        assert_eq!(select_rate(&mut bw, &mut c_bw, settings), Hz24000);
    }
    assert_eq!(bw.lp.frame, 256);
    assert_ne!(bw.lp.delay, [0; 2]);
    settings.voice_active = false;
    assert_eq!(select_rate(&mut bw, &mut c_bw, settings), Hz24000);
    assert_eq!(bw.lp.frame, 0);
    assert_eq!(bw.lp.delay, [0; 2]);
}
