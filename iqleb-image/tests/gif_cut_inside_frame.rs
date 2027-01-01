#[path = "support/gif_fixtures.rs"]
mod gif_fixtures;

use gif_fixtures::{frames_read, lzw};

const TRUNCATED: &str = "the file is truncated or empty";

struct Built {
    bytes: Vec<u8>,
    ends: Vec<usize>,
    frames: Vec<usize>,
}

struct Frame {
    side: u16,
    local: bool,
    interlaced: bool,
}

fn palette(seed: u8) -> Vec<u8> {
    (0..768)
        .map(|index| (index as u8).wrapping_mul(seed).wrapping_add(seed))
        .collect()
}

fn build(global: bool, loop_and_extras: bool, frames: &[Frame]) -> Built {
    let mut bytes = b"GIF89a\x08\x00\x08\x00".to_vec();
    bytes.extend([if global { 0xF7 } else { 0x07 }, 0, 0]);
    if global {
        bytes.extend(palette(3));
    }
    let (mut ends, mut done) = (Vec::new(), Vec::new());
    if loop_and_extras {
        bytes.extend([0x21, 0xFF, 11]);
        bytes.extend(b"NETSCAPE2.0");
        bytes.extend([3, 1, 0, 0, 0]);
    }
    for (index, frame) in frames.iter().enumerate() {
        bytes.extend([0x21, 0xF9, 4, 0x09, 5, 0, 1, 0]);
        bytes.extend([0x2C, 0, 0, 0, 0]);
        bytes.extend(frame.side.to_le_bytes());
        bytes.extend(frame.side.to_le_bytes());
        let table = if frame.local { 0x87 } else { 0 };
        bytes.push(table | if frame.interlaced { 0x40 } else { 0 });
        if frame.local {
            bytes.extend(palette(index as u8 + 5));
        }
        bytes.push(8);
        let pixels: Vec<u8> = (0..usize::from(frame.side).pow(2))
            .map(|pixel| (pixel * 7 + index) as u8)
            .collect();
        for chunk in lzw(&pixels).chunks(20) {
            bytes.push(chunk.len() as u8);
            bytes.extend(chunk);
        }
        bytes.push(0);
        ends.push(bytes.len());
        done.push(bytes.len());
        if loop_and_extras && index == 0 {
            bytes.extend([0x21, 0xFE, 5]);
            bytes.extend(b"hello");
            bytes.push(0);
            ends.push(bytes.len());
            bytes.extend([0x21, 0xFF, 11]);
            bytes.extend(b"XMP DataXMP");
            bytes.extend([2, 1, 2, 0]);
            ends.push(bytes.len());
        }
    }
    ends.push(bytes.len());
    bytes.push(0x3B);
    ends.push(bytes.len());
    Built {
        bytes,
        ends,
        frames: done,
    }
}

fn sweep(built: &Built) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cut.gif");
    for cut in 1..=built.bytes.len() {
        std::fs::write(&path, &built.bytes[..cut]).unwrap();
        let result = frames_read(&path);
        if built.ends.contains(&cut) {
            let complete = built.frames.iter().filter(|&&end| end <= cut).count();
            assert_eq!(result, Ok(complete), "cut {cut}");
        } else {
            assert_eq!(result, Err(TRUNCATED.to_string()), "cut {cut}");
        }
    }
}

fn frame(side: u16, local: bool, interlaced: bool) -> Frame {
    Frame {
        side,
        local,
        interlaced,
    }
}

#[test]
fn a_cut_anywhere_in_local_colour_table_frames_is_refused_except_at_block_boundaries() {
    let built = build(
        false,
        false,
        &[
            frame(8, true, false),
            frame(8, true, false),
            frame(8, true, false),
        ],
    );
    sweep(&built);
}

#[test]
fn a_cut_in_a_gif_with_loop_comment_application_global_table_and_interlacing_is_refused_off_boundary(
) {
    let built = build(
        true,
        true,
        &[
            frame(8, false, true),
            frame(8, true, true),
            frame(8, false, false),
        ],
    );
    sweep(&built);
}

#[test]
fn a_cut_in_a_gif_of_one_pixel_frames_is_refused_off_boundary() {
    let built = build(
        true,
        false,
        &[
            frame(1, false, false),
            frame(1, true, false),
            frame(1, false, false),
        ],
    );
    sweep(&built);
}

#[test]
fn a_gif_missing_only_its_trailer_keeps_all_its_frames() {
    let built = build(
        false,
        true,
        &[
            frame(8, true, false),
            frame(8, true, false),
            frame(8, true, false),
        ],
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("no_trailer.gif");
    std::fs::write(&path, &built.bytes[..built.bytes.len() - 1]).unwrap();
    assert_eq!(frames_read(&path), Ok(3));
    std::fs::write(&path, &built.bytes).unwrap();
    assert_eq!(frames_read(&path), Ok(3));
}
