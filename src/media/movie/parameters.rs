// more needs too much memory, whatsapp itself sends at most this
const MOST_PIXELS: u32 = 1920 * 1088;
const START_CODE: [u8; 4] = [0, 0, 0, 1];

// where a sequence says how demanding it is, and the most the decoder knows, 5.2
const LEVEL_PLACE: usize = 3;
const HIGHEST_LEVEL: u8 = 52;

const PARAMETERS_OF_SEQUENCE: u8 = 7;
const PARAMETERS_OF_PICTURE: u8 = 8;

// what the decoder has to know before the first picture
#[derive(Debug)]
pub struct Parameters {
    // as the decoder wants it, with start codes
    pub bytes: Vec<u8>,
    // how long the number is that says how long a piece is
    size_length: usize,
}

impl Parameters {
    // the file says how long each piece is, the decoder wants a start code before each
    pub fn mark_pieces(&self, sample: &[u8]) -> Vec<u8> {
        let mut marked = Vec::with_capacity(sample.len() + 16);
        let mut rest = sample;

        while let Some((size, after)) = rest.split_at_checked(self.size_length) {
            let mut length = 0;

            for byte in size {
                length = length << 8 | usize::from(*byte);
            }

            let Some((piece, after)) = after.split_at_checked(length) else {
                break;
            };

            rest = after;

            // only those that were checked are used, others could ask for a huge picture
            let kind = piece.first().map(|byte| byte & 31);

            if matches!(kind, None | Some(PARAMETERS_OF_SEQUENCE | PARAMETERS_OF_PICTURE))
                || hides_another(piece)
            {
                continue;
            }

            marked.extend(START_CODE);
            marked.extend(piece);
        }

        marked
    }
}

pub fn read(entry: &[u8]) -> Result<Parameters, String> {
    const CUT_OFF: &str = "the parameters are cut off";

    let size_length = usize::from(entry.get(4).ok_or(CUT_OFF)? & 3) + 1;
    let mut bytes = Vec::new();
    let mut rest = entry.get(5..).ok_or(CUT_OFF)?;
    let mut has_size = false;

    // first those for all pictures, then those for some of them
    for count_bits in [31, 255] {
        let (count, after) = rest.split_first().ok_or(CUT_OFF)?;
        rest = after;

        for _ in 0..count & count_bits {
            let (size, after) = rest.split_at_checked(2).ok_or(CUT_OFF)?;
            let size = usize::from(u16::from_be_bytes([size[0], size[1]]));
            let (piece, after) = after.split_at_checked(size).ok_or(CUT_OFF)?;
            rest = after;

            if hides_another(piece) {
                return Err(String::from("a parameter hides another one"));
            }

            bytes.extend(START_CODE);

            if piece.first().is_some_and(|byte| byte & 31 == PARAMETERS_OF_SEQUENCE) {
                check_size(piece)?;
                has_size = true;
                bytes.extend(lower_level(piece));
            } else {
                bytes.extend(piece);
            }
        }
    }

    if !has_size {
        return Err(String::from("the video does not say how big it is"));
    }

    Ok(Parameters { bytes, size_length })
}

// screen recorders claim the highest level even for a small picture. its real size was checked
fn lower_level(piece: &[u8]) -> Vec<u8> {
    let mut lowered = piece.to_vec();

    if let Some(level) = lowered.get_mut(LEVEL_PLACE) {
        *level = HIGHEST_LEVEL.min(*level);
    }

    lowered
}

// the decoder begins a new piece at each start code, and nobody would have checked it
fn hides_another(piece: &[u8]) -> bool {
    piece.windows(3).any(|bytes| bytes == [0, 0, 1])
}

// before the decoder makes room for it
fn check_size(piece: &[u8]) -> Result<(), String> {
    let pixels = count_pixels(piece).ok_or("the size of the video is damaged")?;

    if pixels > MOST_PIXELS {
        return Err(format!("the video is too big, {pixels} pixels"));
    }

    Ok(())
}

// the order of everything that stands before the size, from the h264 standard
fn count_pixels(piece: &[u8]) -> Option<u32> {
    let mut bits = Bits::new(piece.get(1..)?);
    let profile = bits.take(8)?;

    bits.take(16)?;
    bits.number()?;

    if [100, 110, 122, 244, 44, 83, 86, 118, 128].contains(&profile) {
        let colors = bits.number()?;

        // the decoder knows only the usual one with eight bits
        if colors != 1 || bits.number()? != 0 || bits.number()? != 0 {
            return None;
        }

        bits.take(1)?;

        if bits.take(1)? == 1 {
            for list in 0..8 {
                if bits.take(1)? == 1 {
                    skip_scaling(&mut bits, if list < 6 { 16 } else { 64 })?;
                }
            }
        }
    }

    bits.number()?;

    match bits.number()? {
        0 => {
            bits.number()?;
        }
        1 => {
            bits.take(1)?;
            bits.number()?;
            bits.number()?;

            for _ in 0..u32::min(bits.number()?, 255) {
                bits.number()?;
            }
        }
        _ => {}
    }

    bits.number()?;
    bits.take(1)?;

    let width = bits.number()?.checked_add(1)?.checked_mul(16)?;
    let height = bits.number()?.checked_add(1)?.checked_mul(16)?;
    let has_only_full_pictures = bits.take(1)? == 1;
    let height = if has_only_full_pictures { height } else { height.checked_mul(2)? };

    width.checked_mul(height)
}

fn skip_scaling(bits: &mut Bits, size: u32) -> Option<()> {
    let mut last = 8_i64;
    let mut next = 8_i64;

    for _ in 0..size {
        if next != 0 {
            let coded = i64::from(bits.number()?);
            let step = if coded % 2 == 1 { coded / 2 + 1 } else { -(coded / 2) };

            next = (last + step).rem_euclid(256);
        }

        if next != 0 {
            last = next;
        }
    }

    Some(())
}

struct Bits {
    bytes: Vec<u8>,
    place: usize,
}

impl Bits {
    fn new(piece: &[u8]) -> Self {
        let mut bytes: Vec<u8> = Vec::new();

        let mut zeros = 0;

        // a 3 after two zeros is only there so nothing looks like a start code
        for byte in piece {
            if *byte == 3 && zeros >= 2 {
                zeros = 0;
                continue;
            }

            zeros = if *byte == 0 { zeros + 1 } else { 0 };
            bytes.push(*byte);
        }

        Self { bytes, place: 0 }
    }

    fn take(&mut self, count: u32) -> Option<u32> {
        let mut number = 0;

        for _ in 0..count {
            let byte = self.bytes.get(self.place / 8)?;
            let bit = byte >> (7 - self.place % 8) & 1;

            number = number << 1 | u32::from(bit);
            self.place += 1;
        }

        Some(number)
    }

    // small numbers are short, the zeros in front say how long it is
    fn number(&mut self) -> Option<u32> {
        let mut zeros = 0;

        while self.take(1)? == 0 {
            zeros += 1;

            if zeros > 31 {
                return None;
            }
        }

        let rest = self.take(zeros)?;

        ((1_u32 << zeros) - 1).checked_add(rest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_piece_that_hides_another_one_is_refused() {
        let parameters = Parameters {
            bytes: Vec::new(),
            size_length: 1,
        };
        // the second one has unchecked parameters inside
        let sample = [2, 0x65, 9, 6, 0x65, 0, 0, 1, 0x67, 100, 1, 0x41];

        let marked = parameters.mark_pieces(&sample);
        assert_eq!(marked, [0, 0, 0, 1, 0x65, 9, 0, 0, 0, 1, 0x41]);

        // the same trick before the first picture
        let entry = [1, 100, 0, 31, 0xff, 0xe1, 0, 6, 0x68, 0, 0, 1, 0x67, 100, 0];
        let error = read(&entry).unwrap_err();
        assert!(error.contains("hides"), "{error}");
    }

    #[test]
    fn a_level_the_decoder_does_not_know_is_lowered() {
        const LEVEL_4: u8 = 40;
        const LEVEL_6_2: u8 = 62;

        assert_eq!(lower_level(&[0x67, 100, 0, LEVEL_6_2, 9]), [0x67, 100, 0, HIGHEST_LEVEL, 9]);
        assert_eq!(lower_level(&[0x67, 100, 0, LEVEL_4, 9]), [0x67, 100, 0, LEVEL_4, 9]);
        assert_eq!(lower_level(&[0x67]), [0x67]);
    }
}
