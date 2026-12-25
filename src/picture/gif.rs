use std::time::Duration;

use gif::{Decoder, DisposalMethod};
use image::{Rgba, RgbaImage};

use super::source::Source;
use super::{Frame, to_frame};

/// More than is shown, so shrinking the result still looks smooth.
/// Stickers are drawn at 512 pixels, they keep all of theirs.
const CANVAS_SIDE: u32 = 512;
/// pixels read at once, a row can claim to have 65535 of them
const CHUNK: usize = 4096;

/// Reads a gif piece by piece into a canvas of a fixed size.
/// What the file claims about its own size costs time but never memory.
pub struct GifFrames {
    decoder: Decoder<Source>,
    canvas: RgbaImage,
    /// for every column and row of the canvas, the one of the screen it shows
    columns: Vec<u32>,
    rows: Vec<u32>,
    last: Option<Drawn>,
}

/// The place of the previous frame, and how it wants to be removed.
struct Drawn {
    area: Area,
    disposal: DisposalMethod,
    /// the canvas from before, only for frames that ask for it
    before: Option<RgbaImage>,
}

/// In pixels of the screen. Can reach over its edge.
#[derive(Clone, Copy)]
struct Area {
    left: u32,
    top: u32,
    width: u32,
    height: u32,
}

impl GifFrames {
    pub fn new(source: Source) -> Result<Self, String> {
        let decoder = Decoder::new(source).map_err(|error| error.to_string())?;
        let width = u32::from(decoder.width());
        let height = u32::from(decoder.height());

        if width == 0 || height == 0 {
            return Err("the picture has no size".into());
        }

        let longest = width.max(height).max(CANVAS_SIDE);
        let columns = pick_evenly(width, width * CANVAS_SIDE / longest);
        let rows = pick_evenly(height, height * CANVAS_SIDE / longest);

        Ok(Self {
            decoder,
            canvas: RgbaImage::new(columns.len() as u32, rows.len() as u32),
            columns,
            rows,
            last: None,
        })
    }

    fn read_frame(&mut self) -> Result<Option<Frame>, String> {
        self.remove_last();

        let info = match self.decoder.next_frame_info() {
            Ok(Some(info)) => info,
            Ok(None) => return Ok(None),
            Err(error) => return Err(error.to_string()),
        };

        let area = Area {
            left: info.left.into(),
            top: info.top.into(),
            width: info.width.into(),
            height: info.height.into(),
        };
        let disposal = info.dispose;
        let is_interlaced = info.interlaced;
        let transparent = info.transparent;
        let delay = Duration::from_millis(u64::from(info.delay) * 10);
        let palette = self
            .decoder
            .palette()
            .map_err(|error| error.to_string())?
            .to_vec();

        let before = (disposal == DisposalMethod::Previous).then(|| self.canvas.clone());
        self.last = Some(Drawn {
            area,
            disposal,
            before,
        });

        let mut chunk = [0; CHUNK];

        'rows: for row in row_order(area.height, is_interlaced) {
            let mut done = 0;

            while done < area.width {
                let length = (area.width - done).min(CHUNK as u32);
                let pixels = &mut chunk[..length as usize];

                let is_full = self
                    .decoder
                    .fill_buffer(pixels)
                    .map_err(|error| error.to_string())?;

                // it ends early, the rows it does have are still fine
                if !is_full {
                    break 'rows;
                }

                self.draw(area.left + done, area.top + row, pixels, &palette, transparent);
                done += length;
            }
        }

        Ok(Some(to_frame(&self.canvas, delay)))
    }

    /// Copies the pixels that the canvas shows, everything outside the screen has no place there.
    fn draw(
        &mut self,
        left: u32,
        y: u32,
        pixels: &[u8],
        palette: &[u8],
        transparent: Option<u8>,
    ) {
        let Ok(row) = self.rows.binary_search(&y) else {
            return;
        };

        let start = self.columns.partition_point(|x| *x < left);

        for (column, x) in self.columns.iter().enumerate().skip(start) {
            let Some(&color) = pixels.get((x - left) as usize) else {
                return;
            };

            if Some(color) == transparent {
                continue;
            }

            let place = usize::from(color) * 3;

            if let Some(&[red, green, blue]) = palette.get(place..place + 3) {
                let pixel = Rgba([red, green, blue, 255]);
                self.canvas.put_pixel(column as u32, row as u32, pixel);
            }
        }
    }

    fn remove_last(&mut self) {
        let Some(last) = self.last.take() else {
            return;
        };

        if let Some(before) = last.before {
            self.canvas = before;
        }

        if last.disposal != DisposalMethod::Background {
            return;
        }

        let Area {
            left,
            top,
            width,
            height,
        } = last.area;

        for (column, row, pixel) in self.canvas.enumerate_pixels_mut() {
            let x = self.columns[column as usize];
            let y = self.rows[row as usize];

            if (left..left + width).contains(&x) && (top..top + height).contains(&y) {
                *pixel = Rgba([0; 4]);
            }
        }
    }
}

impl Iterator for GifFrames {
    type Item = Result<Frame, String>;

    fn next(&mut self) -> Option<Self::Item> {
        self.read_frame().transpose()
    }
}

/// The middle of every step when `length` pixels have to fit into `count`.
fn pick_evenly(length: u32, count: u32) -> Vec<u32> {
    let count = count.max(1);

    (0..count)
        .map(|index| (2 * index + 1) * length / (2 * count))
        .collect()
}

/// An interlaced frame sends every eighth row first and fills the gaps after that.
fn row_order(height: u32, is_interlaced: bool) -> Box<dyn Iterator<Item = u32>> {
    if !is_interlaced {
        return Box::new(0..height);
    }

    let rows = (0..height)
        .step_by(8)
        .chain((4..height).step_by(8))
        .chain((2..height).step_by(4))
        .chain((1..height).step_by(2));

    Box::new(rows)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use iced::widget::image::Handle;
    use std::sync::Arc;

    const RED: [u8; 4] = [255, 0, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];
    const NOTHING: [u8; 4] = [0; 4];

    /// colour 0 is red, 1 is blue and 2 is see-through
    const PALETTE: [u8; 9] = [255, 0, 0, 0, 0, 255, 9, 9, 9];

    fn frame(left: u16, top: u16, width: u16, pixels: &[u8]) -> gif::Frame<'static> {
        let height = pixels.len() as u16 / width;
        let mut frame = gif::Frame::from_indexed_pixels(width, height, pixels, Some(2));
        frame.left = left;
        frame.top = top;

        frame
    }

    fn write(width: u16, height: u16, frames: &[gif::Frame<'_>]) -> Vec<u8> {
        let mut encoder = gif::Encoder::new(Vec::new(), width, height, &PALETTE).unwrap();

        for frame in frames {
            encoder.write_frame(frame).unwrap();
        }

        encoder.into_inner().unwrap()
    }

    fn open(file: Vec<u8>) -> GifFrames {
        GifFrames::new(Source::new(file.into(), Arc::default())).unwrap()
    }

    fn pixels(frame: &Frame) -> Vec<[u8; 4]> {
        let Handle::Rgba { pixels, .. } = &frame.handle else {
            panic!("expected decoded pixels");
        };

        pixels.chunks(4).map(|pixel| pixel.try_into().unwrap()).collect()
    }

    fn read_all(file: Vec<u8>) -> Vec<Vec<[u8; 4]>> {
        open(file).map(|frame| pixels(&frame.unwrap())).collect()
    }

    /// One plain red frame of any size on a screen of one pixel, packed like a hostile file:
    /// each code stands for a run one longer than the code before it.
    pub fn huge_frame(side: u16) -> Vec<u8> {
        const CLEAR: u32 = 4;
        const END: u32 = 5;

        let mut packed = Vec::new();
        let mut waiting = 0_u32;
        let mut waiting_bits = 0;
        let mut write = |code: u32, bits: u32| {
            waiting |= code << waiting_bits;
            waiting_bits += bits;

            while waiting_bits >= 8 {
                packed.push(waiting as u8);
                waiting >>= 8;
                waiting_bits -= 8;
            }
        };

        let mut left = i64::from(side) * i64::from(side);
        let mut bits = 3;
        write(CLEAR, bits);

        while left > 0 {
            bits = 3;
            write(0, bits);
            left -= 1;

            for code in 6..4095 {
                if left <= 0 {
                    break;
                }

                write(code, bits);
                // the first of these codes stands for two pixels
                left -= i64::from(code) - 4;

                if code + 1 == 1 << bits && bits < 12 {
                    bits += 1;
                }
            }

            write(CLEAR, bits);
        }

        write(END, 3);
        write(0, 8);

        let mut file = b"GIF89a\x01\0\x01\0\x81\0\0".to_vec();
        file.extend(PALETTE);
        file.extend([0; 3]);
        file.extend(b",\0\0\0\0");
        file.extend(side.to_le_bytes());
        file.extend(side.to_le_bytes());
        file.extend([0, 2]);

        for part in packed.chunks(255) {
            file.push(part.len() as u8);
            file.extend(part);
        }

        file.extend([0, b';']);
        file
    }

    #[test]
    fn huge_frame_on_a_tiny_screen_is_shown_without_its_size_in_memory() {
        let mut frames = open(huge_frame(3000));
        let first = frames.next().unwrap().unwrap();

        assert_eq!(pixels(&first), [RED]);
        assert_eq!(frames.canvas.dimensions(), (1, 1));
        assert!(frames.next().is_none());
    }

    #[test]
    fn canvas_never_grows_with_the_screen() {
        // the header alone claims more than four billion pixels
        let mut file = write(65535, 65535, &[frame(0, 0, 1, &[0])]);
        assert_eq!(open(file.clone()).canvas.dimensions(), (512, 512));

        file[8..10].copy_from_slice(&[1, 0]);
        assert_eq!(open(file).canvas.dimensions(), (512, 1));
    }

    #[test]
    fn offset_and_transparent_pixels_keep_what_is_below() {
        let file = write(
            3,
            2,
            &[
                frame(0, 0, 3, &[0; 6]),
                // reaches over the right and the lower edge
                frame(2, 1, 2, &[1; 4]),
                frame(0, 0, 2, &[2, 1]),
            ],
        );
        let frames = read_all(file);

        assert_eq!(frames[0], [RED; 6]);
        assert_eq!(frames[1], [RED, RED, RED, RED, RED, BLUE]);
        assert_eq!(frames[2], [RED, BLUE, RED, RED, RED, BLUE]);
    }

    #[test]
    fn frames_are_removed_the_way_they_ask_for() {
        let mut cleared = frame(1, 0, 1, &[1]);
        cleared.dispose = DisposalMethod::Background;
        let mut taken_back = frame(0, 0, 1, &[1]);
        taken_back.dispose = DisposalMethod::Previous;

        let file = write(
            3,
            1,
            &[
                frame(0, 0, 3, &[0; 3]),
                cleared,
                taken_back,
                frame(2, 0, 1, &[1]),
            ],
        );
        let frames = read_all(file);

        assert_eq!(frames[1], [RED, BLUE, RED]);
        assert_eq!(frames[2], [BLUE, NOTHING, RED]);
        assert_eq!(frames[3], [RED, NOTHING, BLUE]);
    }

    #[test]
    fn interlaced_rows_land_in_their_place() {
        // the rows as the file stores them: 0 8, 4, 2 6, 1 3 5 7 9
        let order = [0, 8, 4, 2, 6, 1, 3, 5, 7, 9];
        let stored: Vec<u8> = order.map(|row| row % 3).to_vec();

        let mut picture = frame(0, 0, 1, &stored);
        picture.interlaced = true;

        let frames = read_all(write(1, 10, &[picture]));
        let expected: Vec<[u8; 4]> = (0..10).map(|row| [RED, BLUE, NOTHING][row % 3]).collect();

        assert_eq!(frames[0], expected);
    }
}
