// the file format of voice messages, as rfc 3533 and rfc 7845 describe it

use super::opus::{FRAME, RATE};

// it marks the file as ours, any number does
const STREAM: u32 = 0x7761_6963;
// a page can hold 255 short packets, one per second is what phones write
const PACKETS_PER_PAGE: usize = 50;
// the encoder needs a moment before its sound is right
const SKIPPED: u16 = 312;

const FIRST_PAGE: u8 = 2;
const LAST_PAGE: u8 = 4;

// each packet is one frame
pub fn write(packets: &[Vec<u8>]) -> Vec<u8> {
    let mut file = Vec::new();

    let mut head = Vec::from(b"OpusHead");
    head.extend([1, 1]);
    head.extend(SKIPPED.to_le_bytes());
    head.extend(RATE.to_le_bytes());
    head.extend([0; 3]);

    let mut tags = Vec::from(b"OpusTags");
    tags.extend(4_u32.to_le_bytes());
    tags.extend(b"opus");
    tags.extend(0_u32.to_le_bytes());

    write_page(&mut file, FIRST_PAGE, 0, 0, &[head]);
    write_page(&mut file, 0, 0, 1, &[tags]);

    let page_count = packets.len().div_ceil(PACKETS_PER_PAGE);
    let mut samples = 0;

    for (place, packets) in packets.chunks(PACKETS_PER_PAGE).enumerate() {
        let kind = if place + 1 == page_count { LAST_PAGE } else { 0 };

        samples += (packets.len() * FRAME) as u64;
        write_page(&mut file, kind, samples, place as u32 + 2, packets);
    }

    file
}

fn write_page(file: &mut Vec<u8>, kind: u8, samples: u64, number: u32, packets: &[Vec<u8>]) {
    let mut lengths = Vec::new();

    // a length of 255 means that the packet goes on
    for packet in packets {
        lengths.extend(std::iter::repeat_n(255, packet.len() / 255));
        lengths.push((packet.len() % 255) as u8);
    }

    let mut page = Vec::from(b"OggS");
    page.extend([0, kind]);
    page.extend(samples.to_le_bytes());
    page.extend(STREAM.to_le_bytes());
    page.extend(number.to_le_bytes());
    page.extend([0; 4]);
    page.push(lengths.len() as u8);
    page.extend(lengths);

    for packet in packets {
        page.extend(packet);
    }

    // counted while its own place is still empty
    let checksum = checksum(&page);
    page[22..26].copy_from_slice(&checksum.to_le_bytes());

    file.extend(page);
}

fn checksum(bytes: &[u8]) -> u32 {
    const POLYNOMIAL: u32 = 0x04c1_1db7;

    let mut sum = 0_u32;

    for byte in bytes {
        sum ^= u32::from(*byte) << 24;

        for _ in 0..8 {
            let is_high = sum >> 31 == 1;
            sum <<= 1;

            if is_high {
                sum ^= POLYNOMIAL;
            }
        }
    }

    sum
}
