use core::{
    ffi::{c_int, c_void},
    ptr::{self, NonNull},
};

use silkr_core::{
    EncodeOptions, Error, MAX_FRAMES_PER_PACKET, MAX_PACKET_BYTES, Packet, SampleRate,
};

use crate::ffi;

pub(crate) const MAX_FRAME_SAMPLES: usize = SampleRate::Hz48000.samples_per_frame();

struct State(NonNull<c_void>);

impl State {
    fn initialize(
        operation: &'static str,
        init: impl FnOnce(*mut *mut c_void) -> c_int,
    ) -> Result<Self, Error> {
        let mut state = ptr::null_mut();
        check_status(operation, init(&mut state))?;
        NonNull::new(state).map(Self).ok_or(Error::Codec {
            operation,
            status: -100,
        })
    }
}

impl Drop for State {
    fn drop(&mut self) {
        // SAFETY: This pointer came from a successful shim constructor and is uniquely owned.
        unsafe { ffi::silkr_state_free(self.0.as_ptr()) };
    }
}

/// An independent encoder instance holding one packet's configuration.
pub struct Encoder {
    state: State,
    packet_samples: usize,
}

impl Encoder {
    /// Configures an SDK packet to contain one to five 20 ms frames.
    pub fn new(options: EncodeOptions, frames_per_packet: usize) -> Result<Self, Error> {
        if !(1..=MAX_FRAMES_PER_PACKET).contains(&frames_per_packet) {
            return Err(Error::InvalidOption("framesPerPacket"));
        }
        let packet_samples = options.sample_rate.samples_per_frame() * frames_per_packet;
        let state = State::initialize("encoder initialization", |result| {
            // SAFETY: The out pointer refers to a writable pointer slot. The rate and other
            // scalar values are constrained by the Rust option types and packet frame check.
            unsafe {
                ffi::silkr_encoder_create(
                    result,
                    options.sample_rate.hz() as c_int,
                    options.max_internal_sample_rate.hz() as c_int,
                    packet_samples as c_int,
                    options.bit_rate.bps() as c_int,
                    options.packet_loss_percentage.percent().into(),
                    options.complexity as c_int,
                    options.use_in_band_fec.into(),
                    options.use_dtx.into(),
                )
            }
        })?;
        Ok(Self {
            state,
            packet_samples,
        })
    }

    /// Encodes the configured number of PCM samples. DTX may yield an empty payload.
    pub fn encode_packet(
        &mut self,
        pcm: &[i16],
        output: &mut [u8; MAX_PACKET_BYTES],
    ) -> Result<usize, Error> {
        if pcm.len() != self.packet_samples {
            return Err(Error::InvalidOption("packetSamples"));
        }
        let mut written = 0;
        // SAFETY: The initialized state is unique, PCM matches its configured packet length,
        // and the independent output slice has the full SDK payload capacity.
        let status = unsafe {
            ffi::silkr_encoder_packet(
                self.state.0.as_ptr(),
                pcm.as_ptr(),
                output.as_mut_ptr(),
                &mut written,
            )
        };
        check_status("encoding", status)?;
        usize::try_from(written)
            .ok()
            .filter(|&length| length <= output.len())
            .ok_or(Error::Codec {
                operation: "encoding",
                status: -101,
            })
    }
}

/// An independent decoder instance with a fixed PCM output rate.
pub struct Decoder {
    state: State,
    rate: SampleRate,
}

impl Decoder {
    pub fn new(rate: SampleRate) -> Result<Self, Error> {
        let state = State::initialize("decoder initialization", |result| {
            // SAFETY: The out pointer refers to a writable pointer slot for an owned state.
            unsafe { ffi::silkr_decoder_create(result) }
        })?;
        Ok(Self { state, rate })
    }

    /// Decodes a packet, passing one 20 ms PCM frame at a time to `on_frame`.
    /// An empty payload requests one frame of packet loss concealment.
    pub fn decode_packet(
        &mut self,
        packet: Packet<'_>,
        mut on_frame: impl FnMut(&[i16]),
    ) -> Result<(), Error> {
        let length = packet_length(packet)?;
        let mut pcm = [0; MAX_FRAME_SAMPLES];
        for _ in 0..MAX_FRAMES_PER_PACKET {
            let mut written = 0;
            let mut more = 0;
            // SAFETY: The decoder is uniquely owned and initialized. The packet is readable
            // for its checked length, and pcm has capacity for any supported output rate.
            let status = unsafe {
                ffi::silkr_decoder_frame(
                    self.state.0.as_ptr(),
                    self.rate.hz() as c_int,
                    packet.payload.as_ptr(),
                    length,
                    pcm.as_mut_ptr(),
                    &mut written,
                    &mut more,
                )
            };
            if matches!(status, -11 | -12) {
                return Err(Error::CorruptPacket {
                    offset: packet.offset,
                });
            }
            check_status("decoding", status)?;
            let samples = self.rate.samples_per_frame();
            if written != samples as c_int {
                return Err(Error::Codec {
                    operation: "decoding",
                    status: -101,
                });
            }
            on_frame(&pcm[..samples]);
            if more == 0 {
                return Ok(());
            }
        }
        Err(Error::CorruptPacket {
            offset: packet.offset,
        })
    }
}

/// Counts the number of 20 ms frames in a packet without synthesizing audio.
pub fn packet_frames(packet: Packet<'_>) -> Result<usize, Error> {
    let length = packet_length(packet)?;
    if length == 0 {
        return Ok(1);
    }
    // SAFETY: The nonempty payload is readable for the checked length and the shim uses
    // a local decoder state for inspection.
    let frames = unsafe { ffi::silkr_packet_frames(packet.payload.as_ptr(), length) };
    usize::try_from(frames)
        .ok()
        .filter(|count| (1..=MAX_FRAMES_PER_PACKET).contains(count))
        .ok_or(Error::CorruptPacket {
            offset: packet.offset,
        })
}

fn packet_length(packet: Packet<'_>) -> Result<c_int, Error> {
    let length = packet.payload.len();
    if length > MAX_PACKET_BYTES {
        return Err(Error::PacketTooLarge {
            offset: packet.offset,
            length,
        });
    }
    Ok(length as c_int)
}

fn check_status(operation: &'static str, status: c_int) -> Result<(), Error> {
    if status == 0 {
        Ok(())
    } else {
        Err(Error::Codec { operation, status })
    }
}
