//! Stateful packet operations. The JS stream owns framing and cumulative budgets.

use super::{DecodeOptions, EncodeOptions, codec_result, input_view, js_error};
use napi::{
    Env, Result,
    bindgen_prelude::{ArrayBuffer, Buffer},
};
use napi_derive::napi;
use silkr_core::{
    Decoder, Encoder, Error, MAX_FRAMES_PER_PACKET, Packet, SampleRate, inspect_packet,
};

const MAX_SAMPLES: usize = SampleRate::Hz48000.samples_per_frame() * MAX_FRAMES_PER_PACKET;

#[napi]
pub struct PacketEncoder {
    encoder: Option<Box<Encoder>>,
    frames_per_packet: usize,
}

#[napi]
impl PacketEncoder {
    #[napi(constructor)]
    pub fn new(env: Env, options: EncodeOptions, frames_per_packet: f64) -> Result<Self> {
        let (options, _) = codec_result(env, options.validated())?;
        if frames_per_packet.fract() != 0.0
            || !(1.0..=MAX_FRAMES_PER_PACKET as f64).contains(&frames_per_packet)
        {
            return codec_result(env, Err(Error::InvalidOption("framesPerPacket")));
        }
        let frames_per_packet = frames_per_packet as usize;
        let encoder = codec_result(env, Encoder::with_packet_frames(options, frames_per_packet))?;
        Ok(Self {
            encoder: Some(Box::new(encoder)),
            frames_per_packet,
        })
    }

    /// Encode complete frames. A suppressed payload represents all input frames.
    #[napi]
    pub fn encode(
        &mut self,
        env: Env,
        offset: f64,
        length: f64,
        input: ArrayBuffer<'_>,
    ) -> Result<Buffer> {
        let encoder = self
            .encoder
            .as_mut()
            .ok_or_else(|| js_error(env, "INVALID_INPUT", "Encoder is closed"))?;
        let bytes = input_view(env, &input, offset, length)?;
        let options = encoder.options();
        let frame_bytes = options.sample_rate.samples_per_frame() * 2;
        let frames = bytes.len() / frame_bytes;
        if !bytes.len().is_multiple_of(frame_bytes)
            || !(1..=self.frames_per_packet).contains(&frames)
        {
            return codec_result(env, Err(Error::InvalidOption("packetSampleCount")));
        }
        // The final packet may be shorter. Reconfiguration retains codec history.
        codec_result(env, encoder.reconfigure(options, frames))?;
        let mut samples = [0; MAX_SAMPLES];
        let pcm = &mut samples[..bytes.len() / 2];
        for (sample, &pair) in pcm.iter_mut().zip(bytes.as_chunks::<2>().0) {
            *sample = i16::from_le_bytes(pair);
        }
        codec_result(env, encoder.encode_packet(pcm)).map(Buffer::from)
    }

    #[napi]
    pub fn close(&mut self) {
        self.encoder = None;
    }
}

#[napi]
pub struct PacketDecoder {
    decoder: Option<Box<Decoder>>,
}

#[napi]
impl PacketDecoder {
    #[napi(constructor)]
    pub fn new(env: Env, options: DecodeOptions) -> Result<Self> {
        let (options, _) = codec_result(env, options.validated())?;
        Ok(Self {
            decoder: Some(Box::new(Decoder::new(options))),
        })
    }

    /// Decode one raw payload. An empty payload requests exactly one PLC frame.
    #[napi]
    pub fn decode(
        &mut self,
        env: Env,
        packet_offset: f64,
        offset: f64,
        length: f64,
        input: ArrayBuffer<'_>,
    ) -> Result<Buffer> {
        let decoder = self
            .decoder
            .as_mut()
            .ok_or_else(|| js_error(env, "INVALID_INPUT", "Decoder is closed"))?;
        let payload = input_view(env, &input, offset, length)?;
        let packet = packet_at(env, payload, packet_offset)?;
        let mut output = Vec::new();
        let mut allocation_failed = false;
        codec_result(
            env,
            decoder.decode_packet(packet, |frame| {
                if allocation_failed || output.try_reserve_exact(frame.len() * 2).is_err() {
                    allocation_failed = true;
                    return;
                }
                output.extend(frame.iter().flat_map(|sample| sample.to_le_bytes()));
            }),
        )?;
        if allocation_failed {
            return codec_result(env, Err(Error::AllocationFailed));
        }
        Ok(Buffer::from(output))
    }

    #[napi]
    pub fn close(&mut self) {
        self.decoder = None;
    }
}

/// Inspect a packet before decoding when a budget might be exhausted.
#[napi]
pub fn count_frames(
    env: Env,
    offset: f64,
    length: f64,
    input: ArrayBuffer<'_>,
    packet_offset: Option<f64>,
) -> Result<u32> {
    let payload = input_view(env, &input, offset, length)?;
    let packet = packet_at(env, payload, packet_offset.unwrap_or_default())?;
    if payload.is_empty() {
        return Ok(1);
    }
    codec_result(env, inspect_packet(packet)).map(|info| info.frames().len() as u32)
}

fn packet_at(env: Env, payload: &[u8], offset: f64) -> Result<Packet<'_>> {
    if offset.fract() != 0.0
        || !(0.0..=9_007_199_254_740_991.0).contains(&offset)
        || offset > usize::MAX as f64
    {
        return Err(js_error(env, "INVALID_INPUT", "Invalid packet offset"));
    }
    Ok(Packet {
        offset: offset as usize,
        payload,
    })
}
