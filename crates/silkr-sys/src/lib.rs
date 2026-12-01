//! Safe Rust access to the fixed-point Skype SILK SDK.

mod ffi;
mod state;

pub use silkr_core::{DecodeOptions, EncodeOptions, Error};
pub use state::{Decoder, Encoder, packet_frames};

use silkr_core::{Container, Header, MAX_PACKET_BYTES, Writer};
use state::MAX_FRAME_SAMPLES;

/// Encodes signed 16-bit little-endian mono PCM into a SILK v3 file.
///
/// Input must contain at least one complete 20 ms frame. A final partial
/// frame in a longer input is zero-padded to preserve its samples.
pub fn encode(pcm: &[u8], options: EncodeOptions) -> Result<Vec<u8>, Error> {
    if pcm.is_empty() {
        return Err(Error::EmptyPcm);
    }
    if !pcm.len().is_multiple_of(2) {
        return Err(Error::IncompleteSample);
    }

    let samples_per_frame = options.sample_rate.samples_per_frame();
    if pcm.len() < samples_per_frame * 2 {
        return Err(Error::PcmTooShort);
    }
    let header = if options.tencent_header {
        Header::Tencent
    } else {
        Header::Standard
    };
    let mut encoder = Encoder::new(options, 1)?;
    let mut container = Writer::new(header);
    let mut payload = [0; MAX_PACKET_BYTES];
    let mut samples = [0; MAX_FRAME_SAMPLES];
    let samples = &mut samples[..samples_per_frame];
    for frame in pcm.chunks(samples_per_frame * 2) {
        let valid_samples = frame.len() / 2;
        for (sample, bytes) in samples.iter_mut().zip(frame.as_chunks::<2>().0) {
            *sample = i16::from_le_bytes(*bytes);
        }
        samples[valid_samples..].fill(0);
        let bytes = encoder.encode_packet(samples, &mut payload)?;
        container.push(&payload[..bytes])?;
    }
    Ok(container.finish())
}

/// Decodes standard or Tencent SILK v3 into signed 16-bit little-endian mono PCM.
pub fn decode(silk: &[u8], options: DecodeOptions) -> Result<Vec<u8>, Error> {
    let packets = Container::parse(silk)?;
    let mut decoder = Decoder::new(options.sample_rate)?;
    let mut pcm = Vec::new();
    for packet in packets {
        let packet = packet?;
        if packet.payload.is_empty() && !options.loss_concealment {
            return Err(Error::MissingPacket {
                offset: packet.offset,
            });
        }
        decoder.decode_packet(packet, |frame| {
            pcm.extend(frame.iter().flat_map(|sample| sample.to_le_bytes()));
        })?;
    }
    if pcm.is_empty() {
        return Err(Error::EmptyStream);
    }
    Ok(pcm)
}

/// Returns the duration of a standard or Tencent SILK v3 file in milliseconds.
pub fn get_duration(silk: &[u8]) -> Result<u64, Error> {
    silkr_core::get_duration(silk, packet_frames)
}
