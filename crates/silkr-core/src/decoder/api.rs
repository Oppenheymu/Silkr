//! Streaming packet decoding and SILK v3 container decoding.

// Derived from the Skype SILK SDK 1.0.9 fixed-point implementation.
// Copyright (c) 2006-2012, Skype Limited. See NOTICE for license terms.

use alloc::vec::Vec;

use crate::codec::{
    define::{MAX_FRAME_LENGTH, NO_LBRR_THRESHOLD},
    state::DecodeParameters,
};
use crate::resampler::Resampler;
use crate::{
    Container, DecodeOptions, Error, InternalSampleRate, MAX_FRAMES_PER_PACKET, Packet, SampleRate,
};

use super::{frame, packet::read_frames, state::DecoderState};

const MAX_FRAME_SAMPLES: usize = SampleRate::Hz48000.samples_per_frame();

/// An independent pure Rust SILK v3 decoder with a fixed PCM output rate.
pub struct Decoder {
    options: DecodeOptions,
    history: History,
}

#[derive(Clone, Default)]
struct History {
    synthesis: DecoderState,
    resampler: Option<(InternalSampleRate, Resampler)>,
    no_fec_count: usize,
    in_band_fec_offset: usize,
}

impl Decoder {
    pub fn new(options: DecodeOptions) -> Self {
        Self {
            options,
            history: History::default(),
        }
    }

    /// The SDK's tracked LBRR delay in packets, or zero when inactive.
    pub fn in_band_fec_offset(&self) -> usize {
        self.history.in_band_fec_offset
    }

    /// Decodes one packet and passes each 20 ms frame to `on_frame`.
    ///
    /// An empty payload requests one frame of packet loss concealment. For a
    /// malformed packet, the decoder returns an error at the packet offset
    /// and preserves its history without delivering any partial frames.
    pub fn decode_packet(
        &mut self,
        packet: Packet<'_>,
        mut on_frame: impl FnMut(&[i16]),
    ) -> Result<(), Error> {
        let corrupt = Error::CorruptPacket {
            offset: packet.offset,
        };
        if packet.payload.is_empty() && !self.options.loss_concealment {
            return Err(Error::MissingPacket {
                offset: packet.offset,
            });
        }

        let mut next = self.history.clone();
        let mut output = [0; MAX_FRAME_SAMPLES * MAX_FRAMES_PER_PACKET];
        let samples = self.options.sample_rate.samples_per_frame();
        let count = if packet.payload.is_empty() {
            next.decode_frame(
                None,
                false,
                self.options.sample_rate,
                &mut output[..samples],
            )
            .ok_or(corrupt)?;
            1
        } else {
            let (count, last) = read_frames(packet, |index, parameters, pulses| {
                let start = index * samples;
                next.decode_frame(
                    Some((parameters, pulses)),
                    index != 0,
                    self.options.sample_rate,
                    &mut output[start..start + samples],
                )
                .ok_or(corrupt)
            })?;
            next.track_fec(last);
            count
        };
        self.history = next;
        for pcm in output[..count * samples].chunks_exact(samples) {
            on_frame(pcm);
        }
        Ok(())
    }
}

impl History {
    fn decode_frame(
        &mut self,
        frame: Option<(DecodeParameters, &[i32])>,
        conditional: bool,
        output_rate: SampleRate,
        output: &mut [i16],
    ) -> Option<()> {
        let mut filtered = [0; MAX_FRAME_LENGTH];
        let length = frame::decode(&mut self.synthesis, frame, conditional, &mut filtered)?;
        let filtered = &filtered[..length];
        let rate = self.synthesis.rate();
        if rate.hz() == output_rate.hz() {
            self.resampler = None;
            output.copy_from_slice(filtered);
        } else {
            if self
                .resampler
                .as_ref()
                .is_none_or(|(input, _)| *input != rate)
            {
                let resampler = Resampler::new(rate.hz() as i32, output_rate.hz() as i32).ok()?;
                self.resampler = Some((rate, resampler));
            }
            let (_, resampler) = self.resampler.as_mut()?;
            let written = resampler.process(filtered, output).ok()?;
            if written != output.len() {
                return None;
            }
        }
        Some(())
    }

    fn track_fec(&mut self, last: DecodeParameters) {
        if last.indices.vad {
            if let Some(delay) = last.termination.fec_delay() {
                self.in_band_fec_offset = delay;
                self.no_fec_count = 0;
            } else if self.no_fec_count <= NO_LBRR_THRESHOLD {
                self.no_fec_count += 1;
                if self.no_fec_count > NO_LBRR_THRESHOLD {
                    self.in_band_fec_offset = 0;
                }
            }
        }
    }
}

/// Decodes a standard or Tencent SILK v3 stream into signed 16-bit
/// little-endian mono PCM.
pub fn decode_silk(silk: &[u8], options: DecodeOptions) -> Result<Vec<u8>, Error> {
    let packets = Container::parse(silk)?;
    let mut decoder = Decoder::new(options);
    let mut pcm = Vec::new();
    for packet in packets {
        decoder.decode_packet(packet?, |frame| {
            pcm.extend(frame.iter().flat_map(|sample| sample.to_le_bytes()));
        })?;
    }
    if pcm.is_empty() {
        return Err(Error::EmptyStream);
    }
    Ok(pcm)
}
