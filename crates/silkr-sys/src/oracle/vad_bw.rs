//! Reference calls for VAD, input filters, and encoder bandwidth control.

use super::MAX_INTERNAL_SAMPLES;

#[derive(Debug, Default, Eq, PartialEq)]
#[repr(C)]
pub struct VadSnapshot {
    pub analysis: [[i32; 2]; 3],
    pub previous_subframe_energy: [i32; 4],
    pub smoothed_ratio_q8: [i32; 4],
    pub differentiator: i16,
    pub noise_level: [i32; 4],
    pub inverse_noise_level: [i32; 4],
    pub noise_bias: [i32; 4],
    pub frame_count: i32,
}

#[derive(Debug, Default, Eq, PartialEq)]
#[repr(C)]
pub struct VadOutput {
    pub speech_activity_q8: i32,
    pub snr_db_q7: i32,
    pub quality_q15: [i32; 4],
    pub tilt_q15: i32,
}

pub struct Vad(VadSnapshot);

impl Default for Vad {
    fn default() -> Self {
        let mut snapshot = VadSnapshot::default();
        // SAFETY: The SDK VAD state has the snapshot's C layout and is writable.
        unsafe { silkr_oracle_vad_init(&mut snapshot) };
        Self(snapshot)
    }
}

impl Vad {
    pub fn snapshot(&self) -> &VadSnapshot {
        &self.0
    }

    pub fn analyze(&mut self, input: &[i16]) -> VadOutput {
        assert!((8..=MAX_INTERNAL_SAMPLES).contains(&input.len()));
        let mut output = VadOutput::default();
        // SAFETY: The input has enough samples for all three analysis stages and
        // fits the SDK scratch buffers. State and output pointers are writable.
        unsafe {
            silkr_oracle_vad(&mut self.0, &mut output, input.as_ptr(), input.len() as i32);
        }
        output
    }
}

#[derive(Debug, Default, Eq, PartialEq)]
#[repr(C)]
pub struct HpSnapshot {
    pub smooth_q15: [i32; 2],
    pub delay: [i32; 2],
}

pub struct HighPass(HpSnapshot);

impl Default for HighPass {
    fn default() -> Self {
        let mut snapshot = HpSnapshot::default();
        // SAFETY: The bridge writes only to the provided C-layout snapshot.
        unsafe { silkr_oracle_hp_init(&mut snapshot) };
        Self(snapshot)
    }
}

impl HighPass {
    pub fn snapshot(&self) -> &HpSnapshot {
        &self.0
    }

    pub fn filter(
        &mut self,
        input: &[i16],
        output: &mut [i16],
        rate_khz: i32,
        voiced_lag: Option<i16>,
        activity_q8: i32,
        quality_q15: i32,
    ) -> i32 {
        assert!(matches!(rate_khz, 8 | 12 | 16 | 24));
        assert_eq!(input.len(), 20 * rate_khz as usize);
        assert_eq!(input.len(), output.len());
        assert!(voiced_lag.is_none_or(|lag| lag > 0));
        assert!((0..=255).contains(&activity_q8));
        assert!((0..=32767).contains(&quality_q15));
        // SAFETY: Both PCM slices cover one frame at a supported rate, the
        // controls fit their fixed-point domains, and a voiced lag is nonzero.
        unsafe {
            silkr_oracle_hp(
                &mut self.0,
                output.as_mut_ptr(),
                input.as_ptr(),
                rate_khz,
                i32::from(voiced_lag.unwrap_or(0)),
                activity_q8,
                quality_q15,
            )
        }
    }
}

#[derive(Debug, Default, Eq, PartialEq)]
#[repr(C)]
pub struct SwbSnapshot {
    pub delay: [[i32; 2]; 3],
    pub consecutive_samples: i32,
    pub active_speech_ms: i32,
    pub superwideband: i32,
    pub wideband: i32,
}

#[derive(Default)]
pub struct SwbDetector(SwbSnapshot);

impl SwbDetector {
    pub fn snapshot(&self) -> &SwbSnapshot {
        &self.0
    }

    pub fn detect(&mut self, input: &[i16]) {
        assert!(!input.is_empty());
        let len = i32::try_from(input.len()).expect("SDK sample count fits in i32");
        // SAFETY: Input has len readable samples, the SDK caps its scratch reads
        // at one internal frame, and the snapshot matches its writable state.
        unsafe { silkr_oracle_swb(&mut self.0, input.as_ptr(), len) };
    }

    pub fn record_activity(&mut self, activity_q8: i32) {
        assert!((0..=255).contains(&activity_q8));
        // SAFETY: The SDK frame bookkeeping writes only to the valid state.
        unsafe { silkr_oracle_record_activity(&mut self.0, activity_q8) };
    }
}

#[derive(Clone, Copy)]
#[repr(C)]
pub struct BandwidthSettings {
    pub rate_khz: i32,
    pub api_rate_hz: i32,
    pub max_rate_khz: i32,
    pub target_bps: i32,
    pub packet_size_ms: i32,
    pub voice_active: i32,
    pub wideband: i32,
}

#[derive(Debug, Default, Eq, PartialEq)]
#[repr(C)]
pub struct BandwidthSnapshot {
    pub bitrate_diff: i32,
    pub delay: [i32; 2],
    pub frame: i32,
    pub mode: i32,
}

#[derive(Default)]
pub struct Bandwidth(BandwidthSnapshot);

impl Bandwidth {
    pub fn snapshot(&self) -> &BandwidthSnapshot {
        &self.0
    }

    pub fn select_rate(&mut self, settings: BandwidthSettings) -> i32 {
        assert!(matches!(settings.rate_khz, 0 | 8 | 12 | 16 | 24));
        assert!(matches!(
            settings.api_rate_hz,
            8000 | 12000 | 16000 | 24000 | 32000 | 44100 | 48000
        ));
        assert!(matches!(settings.max_rate_khz, 8 | 12 | 16 | 24));
        assert!((5000..=100000).contains(&settings.target_bps));
        assert!((0..=100).contains(&settings.packet_size_ms) && settings.packet_size_ms % 20 == 0);
        assert!(matches!(settings.voice_active, 0 | 1));
        assert!(matches!(settings.wideband, 0 | 1));
        // SAFETY: The settings are in the SDK domain and both C-layout pointers
        // refer to live storage. Only the state may be written.
        unsafe { silkr_oracle_bw(&mut self.0, &settings) }
    }

    pub fn reset_for_rate_change(&mut self) {
        // SAFETY: The bridge resets only the writable LP fields in this state.
        unsafe { silkr_oracle_bw_rate_changed(&mut self.0) };
    }

    pub fn filter(&mut self, input: &[i16], output: &mut [i16]) {
        assert!((1..=MAX_INTERNAL_SAMPLES).contains(&input.len()));
        assert_eq!(output.len(), input.len());
        // SAFETY: The slices are disjoint and cover len samples. The private LP
        // state is only advanced by SDK routines and the rate-change reset.
        unsafe {
            silkr_oracle_lp(
                &mut self.0,
                output.as_mut_ptr(),
                input.as_ptr(),
                input.len() as i32,
            );
        }
    }
}

// SAFETY: The declarations match the bridge and SDK types, including C layout.
unsafe extern "C" {
    fn silkr_oracle_vad_init(state: *mut VadSnapshot);
    fn silkr_oracle_vad(state: *mut VadSnapshot, out: *mut VadOutput, input: *const i16, len: i32);
    fn silkr_oracle_hp_init(state: *mut HpSnapshot);
    fn silkr_oracle_hp(
        state: *mut HpSnapshot,
        out: *mut i16,
        input: *const i16,
        rate_khz: i32,
        lag: i32,
        activity_q8: i32,
        quality_q15: i32,
    ) -> i32;
    fn silkr_oracle_swb(state: *mut SwbSnapshot, input: *const i16, len: i32);
    fn silkr_oracle_record_activity(state: *mut SwbSnapshot, activity_q8: i32);
    fn silkr_oracle_lp(state: *mut BandwidthSnapshot, out: *mut i16, input: *const i16, len: i32);
    fn silkr_oracle_bw_rate_changed(state: *mut BandwidthSnapshot);
    fn silkr_oracle_bw(state: *mut BandwidthSnapshot, settings: *const BandwidthSettings) -> i32;
}
