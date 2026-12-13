use crate::{CodecResult, codec_result, input_view};
use napi::{Env, Result, bindgen_prelude::ArrayBuffer};
use napi_derive::napi;
use silkr_core::{Container, Error, FRAME_DURATION_MS, Header, inspect_packet};

/// Stream metadata read without synthesizing PCM.
#[napi(object, object_from_js = false)]
pub struct AudioInfo {
    #[napi(ts_type = "'tencent' | 'standard'")]
    pub container: String,
    pub duration_ms: f64,
    pub packet_count: f64,
    pub frame_count: f64,
    pub empty_packet_count: f64,
    /// Distinct rates in order of first appearance, excluding missing frames.
    #[napi(ts_type = "Array<8000 | 12000 | 16000 | 24000>")]
    pub internal_sample_rates: Vec<u32>,
    /// Transitions between successive nonempty packets.
    pub rate_changes: f64,
    pub lbrr_delay_one_packets: f64,
    pub lbrr_delay_two_packets: f64,
}

fn inspect_bytes(input: &[u8]) -> CodecResult<AudioInfo> {
    let packets = Container::parse(input)?;
    let mut info = AudioInfo {
        container: match packets.header() {
            Header::Tencent => "tencent",
            Header::Standard => "standard",
        }
        .into(),
        duration_ms: 0.0,
        packet_count: 0.0,
        frame_count: 0.0,
        empty_packet_count: 0.0,
        internal_sample_rates: Vec::new(),
        rate_changes: 0.0,
        lbrr_delay_one_packets: 0.0,
        lbrr_delay_two_packets: 0.0,
    };
    let mut previous = None;
    for packet in packets {
        let packet = packet?;
        info.packet_count += 1.0;
        if packet.payload.is_empty() {
            info.empty_packet_count += 1.0;
            info.frame_count += 1.0;
            continue;
        }
        let packet = inspect_packet(packet)?;
        info.frame_count += packet.frames().len() as f64;
        let rate = packet.sample_rate.hz();
        if previous.replace(rate).is_some_and(|old| old != rate) {
            info.rate_changes += 1.0;
        }
        if !info.internal_sample_rates.contains(&rate) {
            info.internal_sample_rates.push(rate);
        }
        if packet.redundancy(1).is_some() {
            info.lbrr_delay_one_packets += 1.0;
        }
        if packet.redundancy(2).is_some() {
            info.lbrr_delay_two_packets += 1.0;
        }
    }
    if info.packet_count == 0.0 {
        return Err(Error::EmptyStream);
    }
    info.duration_ms = info.frame_count * FRAME_DURATION_MS as f64;
    Ok(info)
}

#[napi]
pub fn inspect(env: Env, offset: f64, length: f64, input: ArrayBuffer<'_>) -> Result<AudioInfo> {
    codec_result(env, inspect_bytes(input_view(env, &input, offset, length)?))
}
