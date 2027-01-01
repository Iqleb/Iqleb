use std::io::{self, Cursor, Read, Seek, SeekFrom};

use image::{DynamicImage, ImageFormat};

use super::Lenient;

const TABLELESS: [u8; 29] = [
    b'G', b'I', b'F', b'8', b'9', b'a', 1, 0, 1, 0, 0, 0, 0, 0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2,
    0x44, 1, 0, 0x3B,
];

struct Touched {
    inner: Cursor<Vec<u8>>,
    calls: usize,
}

impl Read for Touched {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.calls += 1;
        self.inner.read(buf)
    }
}

impl Seek for Touched {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.calls += 1;
        self.inner.seek(pos)
    }
}

fn read_all(reader: &mut impl Read) -> Vec<u8> {
    let mut read = Vec::new();
    reader.read_to_end(&mut read).unwrap();
    read
}

#[test]
fn a_cut_png_is_completed_again_after_seeking_back() {
    let mut whole = Cursor::new(Vec::new());
    DynamicImage::new_rgb8(2, 2)
        .write_to(&mut whole, ImageFormat::Png)
        .unwrap();
    let whole = whole.into_inner();
    let cut = &whole[..whole.len() - 12];
    let mut reader = Lenient::new(Cursor::new(cut), ImageFormat::Png);
    for _ in 0..2 {
        assert_eq!(read_all(&mut reader), whole);
        reader.rewind().unwrap();
    }
}

#[test]
fn a_complete_gif_with_a_global_table_is_read_back_byte_for_byte() {
    let mut whole = Vec::new();
    {
        let mut encoder = gif::Encoder::new(&mut whole, 2, 1, &[0, 0, 0, 255, 255, 255]).unwrap();
        let frame = gif::Frame::from_indexed_pixels(2, 1, vec![0, 1], None);
        encoder.write_frame(&frame).unwrap();
    }
    let mut reader = Lenient::new(Cursor::new(whole.clone()), ImageFormat::Gif);
    assert_eq!(read_all(&mut reader), whole);
}

#[test]
fn a_gif_without_a_table_is_read_with_a_grey_table_after_its_screen_descriptor() {
    let mut reader = Lenient::new(Cursor::new(TABLELESS.to_vec()), ImageFormat::Gif);
    let read = read_all(&mut reader);
    assert_eq!(read.len(), TABLELESS.len() + 768);
    assert_eq!(read[10], 0x87);
    assert_eq!(&read[..10], &TABLELESS[..10]);
    assert_eq!(&read[13 + 3 * 7..13 + 3 * 8], [7, 7, 7]);
    assert_eq!(&read[13 + 768..], &TABLELESS[13..]);
}

#[test]
fn a_rewound_gif_is_filtered_again_from_its_start() {
    let mut reader = Lenient::new(Cursor::new(TABLELESS.to_vec()), ImageFormat::Gif);
    let mut head = [0u8; 20];
    reader.read_exact(&mut head).unwrap();
    reader.rewind().unwrap();
    let mut fresh = Lenient::new(Cursor::new(TABLELESS.to_vec()), ImageFormat::Gif);
    assert_eq!(read_all(&mut reader), read_all(&mut fresh));
}

#[test]
fn a_zero_length_read_leaves_the_stream_alone() {
    let source = Touched {
        inner: Cursor::new(TABLELESS.to_vec()),
        calls: 0,
    };
    let mut reader = Lenient::new(source, ImageFormat::Gif);
    assert_eq!(reader.read(&mut []).unwrap(), 0);
    assert_eq!(reader.inner.calls, 0);
}

#[test]
fn a_stream_that_is_not_a_gif_is_passed_through_without_a_copy() {
    let mut reader = Lenient::new(Cursor::new(vec![7u8; 100_000]), ImageFormat::Png);
    assert_eq!(read_all(&mut reader).len(), 100_000);
    assert_eq!(reader.filtered.capacity(), 0);
}

#[test]
fn the_colour_resolution_bits_of_a_gif_without_a_table_are_kept() {
    let mut bytes = TABLELESS.to_vec();
    bytes[10] = 0x70;
    let mut reader = Lenient::new(Cursor::new(bytes), ImageFormat::Gif);
    assert_eq!(read_all(&mut reader)[10], 0xF7);
}

#[test]
fn asking_for_the_stream_position_does_not_restart_the_filter() {
    let mut fresh = Lenient::new(Cursor::new(TABLELESS.to_vec()), ImageFormat::Gif);
    let whole = read_all(&mut fresh);
    let mut reader = Lenient::new(Cursor::new(TABLELESS.to_vec()), ImageFormat::Gif);
    let mut head = vec![0u8; 20];
    reader.read_exact(&mut head).unwrap();
    reader.stream_position().unwrap();
    head.extend(read_all(&mut reader));
    assert_eq!(head, whole);
}
