use silkr_core::{Header, SampleRate, Writer};
use silkr_oracle::oracle::dec_api as sdk;

use super::pcm::{Signal, pcm_input};

pub(super) const INTERNAL_RATES: [SampleRate; 4] = [
    SampleRate::Hz8000,
    SampleRate::Hz12000,
    SampleRate::Hz16000,
    SampleRate::Hz24000,
];
#[derive(Clone, Copy, Debug)]
pub(super) struct StreamConfig {
    pub(super) input_rate: SampleRate,
    pub(super) internal_rate: u32,
    pub(super) bit_rate: i32,
    pub(super) complexity: i32,
    pub(super) frames_per_packet: usize,
    pub(super) dtx: bool,
    pub(super) fec: bool,
}

impl StreamConfig {
    pub(super) fn new(input_rate: SampleRate, frames_per_packet: usize) -> Self {
        Self {
            input_rate,
            internal_rate: input_rate.hz().min(24000),
            bit_rate: 24000,
            complexity: 2,
            frames_per_packet,
            dtx: false,
            fec: false,
        }
    }
}

impl From<StreamConfig> for sdk::EncoderOptions {
    fn from(config: StreamConfig) -> Self {
        Self {
            input_rate: config.input_rate.hz() as i32,
            internal_rate: config.internal_rate as i32,
            frames_per_packet: config.frames_per_packet,
            bit_rate: config.bit_rate,
            complexity: config.complexity,
            packet_loss: if config.fec { 20 } else { 0 },
            fec: config.fec,
            dtx: config.dtx,
        }
    }
}

pub(super) fn encode(config: StreamConfig, signals: &[Signal]) -> Vec<Vec<u8>> {
    let mut encoder = sdk::Encoder::new(config.into()).unwrap();
    let samples = config.input_rate.samples_per_frame() * config.frames_per_packet;
    let mut seed = 0x26f4_720b;
    signals
        .iter()
        .enumerate()
        .map(|(index, &signal)| {
            let pcm = pcm_input(signal, config.input_rate, samples, index, &mut seed);
            encoder
                .encode_packet(&pcm)
                .unwrap_or_else(|code| panic!("{config:?}, {signal:?}, SDK status {code}"))
        })
        .collect()
}

pub(super) fn framed(header: Header, packets: &[Vec<u8>]) -> Vec<u8> {
    let mut writer = Writer::new(header);
    for payload in packets {
        writer.push(payload).unwrap();
    }
    writer.finish()
}
