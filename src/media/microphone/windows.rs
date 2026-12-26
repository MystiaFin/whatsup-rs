use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Stream, StreamConfig};

use super::Take;

pub struct Microphone(#[allow(dead_code)] Stream);

impl Microphone {
    pub fn open(rate: u32, mut take: impl Take) -> Result<Self, String> {
        let device = cpal::default_host()
            .default_input_device()
            .ok_or("there is no microphone")?;

        // windows only gives what the sound card records
        let config: StreamConfig = device
            .default_input_config()
            .map_err(|error| error.to_string())?
            .into();
        let channel_count = usize::from(config.channels.max(1));
        let step = config.sample_rate as f32 / rate as f32;

        let mut last = 0.0;
        // between the last sample and the next one, in samples of the sound card
        let mut place = 0.0;
        let mut converted = Vec::new();

        let read = move |samples: &[f32], _: &_| {
            converted.clear();

            for channels in samples.chunks_exact(channel_count) {
                let next = channels.iter().sum::<f32>() / channel_count as f32;

                while place < 1.0 {
                    converted.push(last + (next - last) * place);
                    place += step;
                }

                place -= 1.0;
                last = next;
            }

            take(&converted);
        };
        let fail = |error| log::warn!("the microphone has a problem: {error}");

        let stream = device
            .build_input_stream(config, read, fail, None)
            .map_err(|error| error.to_string())?;
        stream.play().map_err(|error| error.to_string())?;

        Ok(Self(stream))
    }
}
