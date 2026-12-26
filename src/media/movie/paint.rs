use image::RgbaImage;
use image::imageops;
use openh264::decoder::DecodedYUV;
use openh264::formats::YUVSource;

use super::Turn;

// steps between two pixels
const STEPS: usize = 256;
// what is smaller than this uses the older way to store colors
const SMALLEST_SHARP_SIDE: usize = 577;

// brightness and two color differences, each in its own plane
struct Plane<'a> {
    pixels: &'a [u8],
    stride: usize,
    width: usize,
    height: usize,
}

// how much a color difference changes red, green and blue. in 1024ths
struct Colors {
    red: i32,
    green: (i32, i32),
    blue: i32,
}

const OLD_COLORS: Colors = Colors {
    red: 1634,
    green: (401, 832),
    blue: 2066,
};
const SHARP_COLORS: Colors = Colors {
    red: 1836,
    green: (218, 546),
    blue: 2163,
};
const BRIGHTNESS: i32 = 1192;
const DARKEST: i32 = 16;

// as large as it fits into the room, upright and in the colors of the screen
pub fn paint(picture: &DecodedYUV, turn: Turn, room: (u32, u32)) -> RgbaImage {
    let is_turned = matches!(turn, Turn::Quarter | Turn::ThreeQuarters);
    let room = if is_turned { (room.1, room.0) } else { room };
    let painted = scale(picture, room);

    match turn {
        Turn::None => painted,
        Turn::Quarter => imageops::rotate90(&painted),
        Turn::Half => imageops::rotate180(&painted),
        Turn::ThreeQuarters => imageops::rotate270(&painted),
    }
}

fn scale(picture: &DecodedYUV, room: (u32, u32)) -> RgbaImage {
    let (own_width, own_height) = picture.dimensions();
    let strides = picture.strides();
    let (width, height) = fit((own_width, own_height), room);

    let plane = |pixels, stride, width, height| Plane {
        pixels,
        stride,
        width,
        height,
    };
    let (half_width, half_height) = (own_width.div_ceil(2), own_height.div_ceil(2));
    let planes = [
        plane(picture.y(), strides.0, own_width, own_height),
        plane(picture.u(), strides.1, half_width, half_height),
        plane(picture.v(), strides.2, half_width, half_height),
    ];

    let colors = if own_width.min(own_height) < SMALLEST_SHARP_SIDE {
        OLD_COLORS
    } else {
        SHARP_COLORS
    };

    let places = planes.each_ref().map(|plane| find_places(plane.width, width));
    let mut blended = planes.each_ref().map(|plane| vec![0_u8; plane.width]);
    let mut pixels = vec![255_u8; width * height * 4];

    for (row, line) in pixels.chunks_exact_mut(width * 4).enumerate() {
        for (plane, blended) in planes.iter().zip(&mut blended) {
            blend_rows(plane, row, height, blended);
        }

        let [light, blue, red] = &blended;

        for (column, pixel) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let light = pick(light, places[0][column]);
            let blue = pick(blue, places[1][column]) - 128;
            let red = pick(red, places[2][column]) - 128;

            let light = (light - DARKEST) * BRIGHTNESS + 512;
            let green = light - blue * colors.green.0 - red * colors.green.1;

            pixel[0] = to_byte(light + red * colors.red);
            pixel[1] = to_byte(green);
            pixel[2] = to_byte(light + blue * colors.blue);
        }
    }

    RgbaImage::from_raw(width as u32, height as u32, pixels).unwrap_or_default()
}

fn fit((width, height): (usize, usize), room: (u32, u32)) -> (usize, usize) {
    let across = room.0.max(1) as f32 / width.max(1) as f32;
    let down = room.1.max(1) as f32 / height.max(1) as f32;
    let scale = f32::min(across, down);
    let resize = |side: usize| ((side as f32 * scale).round() as usize).max(1);

    (resize(width), resize(height))
}

// the pixel to the left of each new one, and how far it is on its way to the next
fn find_places(from: usize, to: usize) -> Vec<(usize, i32)> {
    (0..to).map(|place| find_place(place, from, to)).collect()
}

fn find_place(place: usize, from: usize, to: usize) -> (usize, i32) {
    // from the middle of one pixel to the middle of the other
    let steps = ((2 * place + 1) * from * STEPS / (2 * to)).saturating_sub(STEPS / 2);
    let steps = steps.min((from - 1) * STEPS);

    (steps / STEPS, (steps % STEPS) as i32)
}

fn blend_rows(plane: &Plane, row: usize, height: usize, blended: &mut [u8]) {
    let (row, share) = find_place(row, plane.height, height);
    let below = usize::min(row + 1, plane.height - 1);
    let above = &plane.pixels[row * plane.stride..][..plane.width];
    let below = &plane.pixels[below * plane.stride..][..plane.width];

    for ((blended, above), below) in blended.iter_mut().zip(above).zip(below) {
        *blended = blend(*above, *below, share) as u8;
    }
}

fn pick(row: &[u8], (place, share): (usize, i32)) -> i32 {
    let next = usize::min(place + 1, row.len() - 1);

    blend(row[place], row[next], share)
}

fn blend(from: u8, to: u8, share: i32) -> i32 {
    let (from, to) = (i32::from(from), i32::from(to));

    from + ((to - from) * share) / STEPS as i32
}

fn to_byte(color: i32) -> u8 {
    (color >> 10).clamp(0, 255) as u8
}
