use silkr_core::SampleRate;

pub(super) const OUTPUT_RATES: [SampleRate; 7] = [
    SampleRate::Hz8000,
    SampleRate::Hz12000,
    SampleRate::Hz16000,
    SampleRate::Hz24000,
    SampleRate::Hz32000,
    SampleRate::Hz44100,
    SampleRate::Hz48000,
];

#[derive(Clone, Copy, Debug)]
pub(super) enum Signal {
    Silence,
    Tone,
    Noise,
    Limits,
}

pub(super) fn random(seed: &mut i32) -> u32 {
    *seed = silkr_oracle::oracle::fixed::rand32(*seed);
    *seed as u32
}

pub(super) fn pcm_input(
    signal: Signal,
    rate: SampleRate,
    samples: usize,
    packet: usize,
    seed: &mut i32,
) -> Vec<i16> {
    (0..samples)
        .map(|index| match signal {
            Signal::Silence => 0,
            Signal::Tone => {
                let time = (packet * samples + index) as f64 / f64::from(rate.hz());
                let phase = core::f64::consts::TAU * time * 223.0;
                (18000.0 * phase.sin() + 2500.0 * (phase * 3.0).sin()) as i16
            }
            Signal::Noise => (random(seed) >> 16) as i16,
            Signal::Limits if index.is_multiple_of(2) => i16::MIN,
            Signal::Limits => i16::MAX,
        })
        .collect()
}
