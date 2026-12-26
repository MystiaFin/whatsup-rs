use std::ptr::NonNull;

use unsafe_libopus::{
    OPUS_APPLICATION_VOIP, OPUS_OK, OpusDecoder, OpusEncoder, opus_decode_float,
    opus_decoder_create, opus_decoder_destroy, opus_encode_float, opus_encoder_create,
    opus_encoder_destroy,
};

pub const RATE: u32 = 48_000;
// samples of 20 ms, what phones use
pub const FRAME: usize = 960;
// 120 ms, no packet holds more
const LONGEST_FRAME: usize = 5760;
const LARGEST_PACKET: usize = 1275;

// always gives back two channels
pub struct Decoder(NonNull<OpusDecoder>);

// only one thread uses it at a time, it can move between them
unsafe impl Send for Decoder {}

impl Decoder {
    pub fn new() -> Result<Self, String> {
        let mut problem = OPUS_OK;
        let decoder = unsafe { opus_decoder_create(RATE as i32, 2, &mut problem) };

        NonNull::new(decoder)
            .map(Self)
            .ok_or_else(|| format!("opus answered {problem}"))
    }

    pub fn decode(&mut self, packet: &[u8]) -> Result<Vec<f32>, String> {
        // an empty packet would mean that one was lost
        if packet.is_empty() {
            return Err(String::from("the packet is empty"));
        }

        let size = i32::try_from(packet.len()).map_err(|error| error.to_string())?;
        let mut samples = vec![0.0; LONGEST_FRAME * 2];

        // the buffer has room for the longest frame in both channels
        let count = unsafe {
            opus_decode_float(
                self.0.as_mut(),
                packet.as_ptr(),
                size,
                samples.as_mut_ptr(),
                LONGEST_FRAME as i32,
                0,
            )
        };
        let count = usize::try_from(count).map_err(|_| format!("opus answered {count}"))?;

        samples.truncate(count * 2);

        Ok(samples)
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        unsafe { opus_decoder_destroy(self.0.as_ptr()) }
    }
}

// for one channel with a voice
pub struct Encoder(NonNull<OpusEncoder>);

unsafe impl Send for Encoder {}

impl Encoder {
    pub fn new() -> Result<Self, String> {
        let mut problem = OPUS_OK;
        let encoder = unsafe {
            opus_encoder_create(RATE as i32, 1, OPUS_APPLICATION_VOIP, &mut problem)
        };

        NonNull::new(encoder)
            .map(Self)
            .ok_or_else(|| format!("opus answered {problem}"))
    }

    pub fn encode(&mut self, frame: &[f32; FRAME]) -> Result<Vec<u8>, String> {
        let mut packet = vec![0; LARGEST_PACKET];

        let size = unsafe {
            opus_encode_float(
                self.0.as_mut(),
                frame.as_ptr(),
                FRAME as i32,
                packet.as_mut_ptr(),
                LARGEST_PACKET as i32,
            )
        };
        let size = usize::try_from(size).map_err(|_| format!("opus answered {size}"))?;

        packet.truncate(size);

        Ok(packet)
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        unsafe { opus_encoder_destroy(self.0.as_ptr()) }
    }
}
