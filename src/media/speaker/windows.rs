use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, Stream, StreamConfig};

use super::Fill;

pub struct Device(Stream);

impl Device {
    pub fn open(rate: u32, mut fill: impl Fill) -> Result<Self, String> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("there is no speaker")?;

        // windows turns it into what the sound card wants
        let config = StreamConfig {
            channels: 2,
            sample_rate: rate,
            buffer_size: BufferSize::Default,
        };

        let write = move |samples: &mut [f32], _: &_| {
            let (samples, _) = samples.as_chunks_mut::<2>();

            fill(samples);
        };
        let fail = |error| log::warn!("the speaker has a problem: {error}");

        let stream = device
            .build_output_stream(config, write, fail, None)
            .map_err(|error| error.to_string())?;

        Ok(Self(stream))
    }

    pub fn set_paused(&self, is_paused: bool) -> Result<(), String> {
        let result = if is_paused {
            self.0.pause()
        } else {
            self.0.play()
        };

        result.map_err(|error| error.to_string())
    }
}
