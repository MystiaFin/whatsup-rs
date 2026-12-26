use std::io::{Read, Seek, SeekFrom};

use super::parameters::{self, Parameters};

// it holds the tables below, ten hours of video need less
const LARGEST_HEADER: u64 = 16 * 1024 * 1024;
const MOST_SAMPLES: usize = 500_000;
const LARGEST_SAMPLE: u32 = 8 * 1024 * 1024;

// one coded picture inside the file
#[derive(Debug, Clone, Copy)]
pub struct Sample {
    offset: u64,
    pub size: u32,
    // when it is shown, in seconds
    pub at: f64,
    // it needs no other picture
    pub is_whole: bool,
}

// how far the pictures have to be turned to the right
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Turn {
    None,
    Quarter,
    Half,
    ThreeQuarters,
}

// the pictures of an mp4, in the order they are decoded
#[derive(Debug)]
pub struct Track {
    pub parameters: Parameters,
    pub turn: Turn,
    // upright, as the file says
    pub size: (u32, u32),
    pub samples: Vec<Sample>,
}

impl Track {
    pub fn read(file: &mut (impl Read + Seek)) -> Result<Self, String> {
        let header = read_header(file)?;

        for (name, track) in Boxes(&header) {
            if name != *b"trak" {
                continue;
            }

            let media = find(track, b"mdia").ok_or("a track is empty")?;
            let handler = find(media, b"hdlr").and_then(|handler| handler.get(8..12));

            if handler == Some(b"vide") {
                return read_track(track, media);
            }
        }

        Err(String::from("there is no video in the file"))
    }

    pub fn seconds(&self) -> f64 {
        let mut last = 0.0;

        for sample in &self.samples {
            last = f64::max(last, sample.at);
        }

        last
    }

    // where decoding has to begin to show what is there at this time
    pub fn start_for(&self, seconds: f64) -> usize {
        let mut start = 0;

        for (place, sample) in self.samples.iter().enumerate() {
            if sample.is_whole && sample.at <= seconds {
                start = place;
            }
        }

        start
    }
}

impl Sample {
    pub fn read(&self, file: &mut (impl Read + Seek)) -> Result<Vec<u8>, String> {
        if self.size > LARGEST_SAMPLE {
            return Err(String::from("a picture is too big"));
        }

        read_at(file, self.offset, u64::from(self.size))
    }
}

fn read_at(file: &mut (impl Read + Seek), offset: u64, size: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();

    file.seek(SeekFrom::Start(offset))
        .and_then(|_| file.take(size).read_to_end(&mut bytes))
        .map_err(|error| error.to_string())?;

    // the size comes from the file, so nothing is reserved for it
    if bytes.len() as u64 != size {
        return Err(String::from("the file is cut off"));
    }

    Ok(bytes)
}

// it can stand before or after the pictures
fn read_header(file: &mut (impl Read + Seek)) -> Result<Vec<u8>, String> {
    let mut offset = 0;

    loop {
        let start = read_at(file, offset, 8)?;
        let (mut size, name) = (u64::from(number(&start, 0)?), &start[4..8]);
        let mut start_size = 8;

        if size == 1 {
            let long_size = read_at(file, offset + 8, 8)?;

            size = u64::from(number(&long_size, 0)?) << 32 | u64::from(number(&long_size, 4)?);
            start_size = 16;
        }

        let content_size = size
            .checked_sub(start_size)
            .ok_or("the file has no tables")?;

        if name == b"moov" {
            if content_size > LARGEST_HEADER {
                return Err(String::from("the tables are too big"));
            }

            return read_at(file, offset + start_size, content_size);
        }

        offset = offset.checked_add(size).ok_or("the file is damaged")?;
    }
}

fn read_track(track: &[u8], media: &[u8]) -> Result<Track, String> {
    let tables = find(media, b"minf")
        .and_then(|info| find(info, b"stbl"))
        .ok_or("the video has no tables")?;

    // a fixed part comes before the first entry, and another one before its details
    let entry = find(tables, b"stsd")
        .and_then(|kinds| kinds.get(8..))
        .and_then(|entries| find(entries, b"avc1"))
        .ok_or("the video is not h264")?;
    let details = entry
        .get(78..)
        .and_then(|details| find(details, b"avcC"))
        .ok_or("the video is not h264")?;

    let turn = find(track, b"tkhd").map_or(Turn::None, read_turn);

    Ok(Track {
        parameters: parameters::read(details)?,
        turn,
        size: read_size(entry, turn),
        samples: read_samples(media, tables)?,
    })
}

fn read_size(entry: &[u8], turn: Turn) -> (u32, u32) {
    let side = |place: usize| u32::from(entry[place]) << 8 | u32::from(entry[place + 1]);
    let (width, height) = (side(24), side(26));

    match turn {
        Turn::Quarter | Turn::ThreeQuarters => (height, width),
        Turn::None | Turn::Half => (width, height),
    }
}

fn read_turn(header: &[u8]) -> Turn {
    // the times are longer in the second version
    let matrix = if header.first() == Some(&1) { 52 } else { 40 };
    let sign = |place: usize| number(header, matrix + place * 4).map_or(0, |part| (part as i32).signum());

    match (sign(0), sign(1)) {
        (0, 1) => Turn::Quarter,
        (-1, 0) => Turn::Half,
        (0, -1) => Turn::ThreeQuarters,
        _ => Turn::None,
    }
}

fn read_samples(media: &[u8], tables: &[u8]) -> Result<Vec<Sample>, String> {
    let sizes = find(tables, b"stsz").ok_or("the video has no sizes")?;
    let same_size = number(sizes, 4)?;
    let count = number(sizes, 8)? as usize;

    if count == 0 || count > MOST_SAMPLES {
        return Err(format!("the video has {count} pictures"));
    }

    let mut samples = Vec::new();

    for place in 0..count {
        let size = match same_size {
            0 => number(sizes, 12 + place * 4)?,
            size => size,
        };

        samples.push(Sample {
            offset: 0,
            size,
            at: 0.0,
            is_whole: true,
        });
    }

    place_samples(tables, &mut samples)?;
    time_samples(media, tables, &mut samples)?;

    // without this table all of them are whole
    if let Some(whole) = find(tables, b"stss") {
        for sample in &mut samples {
            sample.is_whole = false;
        }

        for place in 0..entry_count(whole, 4)? {
            let sample = number(whole, 8 + place * 4)? as usize;

            if let Some(sample) = samples.get_mut(sample.wrapping_sub(1)) {
                sample.is_whole = true;
            }
        }
    }

    Ok(samples)
}

// they lie in groups, and only the start of each group is known
fn place_samples(tables: &[u8], samples: &mut [Sample]) -> Result<(), String> {
    let sizes_of_groups = find(tables, b"stsc").ok_or("the video has no groups")?;
    let run_count = entry_count(sizes_of_groups, 12)?;

    let (offsets, is_long) = match (find(tables, b"stco"), find(tables, b"co64")) {
        (Some(offsets), _) => (offsets, false),
        (None, Some(offsets)) => (offsets, true),
        (None, None) => return Err(String::from("the video has no places")),
    };
    let group_count = entry_count(offsets, if is_long { 8 } else { 4 })?;

    let mut samples = samples.iter_mut();
    let mut run = 0;

    for group in 0..group_count {
        // the groups count from 1, a run lasts until the next one begins
        while run + 1 < run_count
            && number(sizes_of_groups, 8 + (run + 1) * 12)? as usize <= group + 1
        {
            run += 1;
        }

        let mut offset = if is_long {
            let high = u64::from(number(offsets, 8 + group * 8)?);

            high << 32 | u64::from(number(offsets, 12 + group * 8)?)
        } else {
            u64::from(number(offsets, 8 + group * 4)?)
        };

        for _ in 0..number(sizes_of_groups, 12 + run * 12)? {
            let Some(sample) = samples.next() else {
                return Ok(());
            };

            sample.offset = offset;
            offset = offset.saturating_add(u64::from(sample.size));
        }
    }

    if samples.next().is_some() {
        return Err(String::from("some pictures have no place"));
    }

    Ok(())
}

fn time_samples(media: &[u8], tables: &[u8], samples: &mut [Sample]) -> Result<(), String> {
    let header = find(media, b"mdhd").ok_or("the video has no clock")?;
    let is_long = header.first() == Some(&1);
    let ticks_per_second = f64::from(number(header, if is_long { 20 } else { 12 })?.max(1));

    let steps = find(tables, b"stts").ok_or("the video has no times")?;
    let mut decoded_at = 0_u64;
    let mut ticks = Vec::new();

    'steps: for entry in 0..entry_count(steps, 8)? {
        let step = u64::from(number(steps, 12 + entry * 8)?);

        for _ in 0..number(steps, 8 + entry * 8)? {
            if ticks.len() == samples.len() {
                break 'steps;
            }

            ticks.push(decoded_at as i64);
            decoded_at += step;
        }
    }

    // pictures that need a later one are decoded in another order than they are shown
    if let Some(delays) = find(tables, b"ctts") {
        let mut later = ticks.iter_mut();

        'delays: for entry in 0..entry_count(delays, 8)? {
            let delay = number(delays, 12 + entry * 8)? as i32;

            for _ in 0..number(delays, 8 + entry * 8)? {
                let Some(ticks) = later.next() else {
                    break 'delays;
                };

                *ticks += i64::from(delay);
            }
        }
    }

    // the first one that is shown starts the video
    let start = ticks.iter().copied().min().unwrap_or(0);

    if ticks.len() != samples.len() {
        return Err(String::from("some pictures have no time"));
    }

    for (sample, ticks) in samples.iter_mut().zip(ticks) {
        sample.at = (ticks - start) as f64 / ticks_per_second;
    }

    Ok(())
}

// as many as the table claims, but not more than fit
fn entry_count(table: &[u8], entry_size: usize) -> Result<usize, String> {
    let room = table.len().saturating_sub(8) / entry_size;

    Ok(usize::min(number(table, 4)? as usize, room))
}

fn number(bytes: &[u8], place: usize) -> Result<u32, String> {
    let bytes = bytes.get(place..place + 4).ok_or("a table is cut off")?;

    Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn find<'a>(bytes: &'a [u8], wanted: &[u8; 4]) -> Option<&'a [u8]> {
    Boxes(bytes)
        .find(|(name, _)| name == wanted)
        .map(|(_, content)| content)
}

// an mp4 is made of boxes with a size and a name, some with more boxes inside
struct Boxes<'a>(&'a [u8]);

impl<'a> Iterator for Boxes<'a> {
    type Item = ([u8; 4], &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        let size = number(self.0, 0).ok()? as usize;
        let name = self.0.get(4..8)?.try_into().ok()?;
        let content = self.0.get(8..size)?;

        self.0 = &self.0[size..];

        Some((name, content))
    }
}
