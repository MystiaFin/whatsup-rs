use iced::futures::executor::block_on;
use pulseaudio::protocol::{
    ChannelMap, ChannelVolume, DEFAULT_SINK, PlaybackStreamParams, SampleFormat, SampleSpec,
    stream::{BufferAttr, StreamFlags},
};
use pulseaudio::{AsPlaybackSource, Client, PlaybackStream};

use super::{Fill, LATENCY};

// two channels with four bytes each
const FRAME_SIZE: usize = 8;

pub struct Device(PlaybackStream);

impl Device {
    pub fn open(rate: u32, mut fill: impl Fill) -> Result<Self, String> {
        let client = Client::from_env(c"whatsup-rs").map_err(|error| error.to_string())?;
        let waiting = (LATENCY.as_secs_f32() * rate as f32) as u32 * FRAME_SIZE as u32;

        let parameters = PlaybackStreamParams {
            sample_spec: SampleSpec {
                format: SampleFormat::Float32Le,
                channels: 2,
                sample_rate: rate,
            },
            channel_map: ChannelMap::stereo(),
            cvolume: Some(ChannelVolume::norm(2)),
            sink_name: Some(DEFAULT_SINK.to_owned()),
            buffer_attr: BufferAttr {
                target_length: waiting,
                ..BufferAttr::default()
            },
            flags: StreamFlags {
                start_corked: true,
                adjust_latency: true,
                ..StreamFlags::default()
            },
            ..PlaybackStreamParams::default()
        };

        let mut samples = Vec::new();
        let write = move |bytes: &mut [u8]| {
            samples.clear();
            samples.resize(bytes.len() / FRAME_SIZE, [0.0; 2]);
            fill(&mut samples);

            for (bytes, [left, right]) in bytes.as_chunks_mut::<FRAME_SIZE>().0.iter_mut().zip(&samples) {
                bytes[..4].copy_from_slice(&left.to_le_bytes());
                bytes[4..].copy_from_slice(&right.to_le_bytes());
            }

            samples.len() * FRAME_SIZE
        };

        block_on(client.create_playback_stream(parameters, write.as_playback_source()))
            .map(Self)
            .map_err(|error| error.to_string())
    }

    pub fn set_paused(&self, is_paused: bool) -> Result<(), String> {
        let result = if is_paused {
            block_on(self.0.cork())
        } else {
            block_on(self.0.uncork())
        };

        result.map_err(|error| error.to_string())
    }
}
