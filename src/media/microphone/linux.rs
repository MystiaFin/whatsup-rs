use iced::futures::executor::block_on;
use pulseaudio::protocol::{
    ChannelMap, ChannelVolume, DEFAULT_SOURCE, RecordStreamParams, SampleFormat, SampleSpec,
    stream::{BufferAttr, StreamFlags},
};
use pulseaudio::{Client, RecordStream};

use super::Take;

const SAMPLE_SIZE: usize = 4;
// otherwise the time would jump by whole seconds
const PIECES_PER_SECOND: u32 = 25;

pub struct Microphone(#[allow(dead_code)] RecordStream);

impl Microphone {
    pub fn open(rate: u32, mut take: impl Take) -> Result<Self, String> {
        let client = Client::from_env(c"whatsup-rs").map_err(|error| error.to_string())?;

        let parameters = RecordStreamParams {
            sample_spec: SampleSpec {
                format: SampleFormat::Float32Le,
                channels: 1,
                sample_rate: rate,
            },
            channel_map: ChannelMap::mono(),
            cvolume: Some(ChannelVolume::norm(1)),
            source_name: Some(DEFAULT_SOURCE.to_owned()),
            buffer_attr: BufferAttr {
                fragment_size: rate / PIECES_PER_SECOND * SAMPLE_SIZE as u32,
                ..BufferAttr::default()
            },
            flags: StreamFlags {
                adjust_latency: true,
                ..StreamFlags::default()
            },
            ..RecordStreamParams::default()
        };

        let mut samples = Vec::new();
        let read = move |bytes: &[u8]| {
            samples.clear();

            for sample in bytes.as_chunks::<SAMPLE_SIZE>().0 {
                samples.push(f32::from_le_bytes([sample[0], sample[1], sample[2], sample[3]]));
            }

            take(&samples);
        };

        block_on(client.create_record_stream(parameters, read))
            .map(Self)
            .map_err(|error| error.to_string())
    }
}
