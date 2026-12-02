use core::ffi::{c_int, c_void};

unsafe extern "C" {
    /// Initializes a uniquely owned SDK encoder and stores it in `result` on success.
    pub(super) fn silkr_encoder_create(
        result: *mut *mut c_void,
        rate: c_int,
        internal_rate: c_int,
        packet_samples: c_int,
        bit_rate: c_int,
        loss: c_int,
        complexity: c_int,
        fec: c_int,
        dtx: c_int,
    ) -> c_int;

    /// Reads one configured packet of PCM and writes at most 1,024 payload bytes.
    pub(super) fn silkr_encoder_packet(
        state: *mut c_void,
        pcm: *const i16,
        output: *mut u8,
        written: *mut c_int,
    ) -> c_int;

    /// Initializes a uniquely owned SDK decoder and stores it in `result` on success.
    pub(super) fn silkr_decoder_create(result: *mut *mut c_void) -> c_int;

    /// Writes at most 960 PCM samples and indicates if the packet contains another frame.
    #[cfg(feature = "engine")]
    pub(super) fn silkr_decoder_frame(
        state: *mut c_void,
        rate: c_int,
        packet: *const u8,
        length: c_int,
        output: *mut i16,
        written: *mut c_int,
        more: *mut c_int,
    ) -> c_int;

    /// Inspects an encoded packet and returns zero if it is corrupt.
    #[cfg(feature = "engine")]
    pub(super) fn silkr_packet_frames(packet: *const u8, length: c_int) -> c_int;

    /// Releases a state returned by one of the SDK constructors.
    pub(super) fn silkr_state_free(state: *mut c_void);
}
