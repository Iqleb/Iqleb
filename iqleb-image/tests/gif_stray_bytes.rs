use std::path::PathBuf;

use iqleb_image::{decode_frame, frame_count};

fn write(bytes: &[u8]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("probe.gif");
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

fn two_frames(between: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let palette = [255, 0, 0, 0, 0, 255];
        let mut encoder = gif::Encoder::new(&mut out, 2, 1, &palette).unwrap();
        for index in 0..2 {
            let frame = gif::Frame::from_indexed_pixels(2, 1, vec![index; 2], None);
            encoder.write_frame(&frame).unwrap();
        }
    }
    let second = out
        .windows(2)
        .rposition(|pair| pair == [0x21, 0xF9])
        .unwrap();
    out.splice(second..second, between.iter().copied());
    out
}

#[test]
fn bytes_that_start_no_block_between_two_frames_are_skipped() {
    let (_dir, path) = write(&two_frames(b"GIF89a\x64\x00\x64\x00\x81\x00\x00"));
    assert_eq!(frame_count(&path).unwrap(), 2);
    assert_eq!(
        decode_frame(&path, 1).unwrap().to_rgba8().2[..4],
        [0, 0, 255, 255]
    );
}

#[test]
fn padding_zeros_between_two_frames_are_skipped() {
    let (_dir, path) = write(&two_frames(&[0, 0, 0, 0]));
    assert_eq!(frame_count(&path).unwrap(), 2);
}

#[test]
fn a_flipped_image_separator_drops_its_frame_and_the_rest_converts() {
    let mut bytes = two_frames(&[]);
    let second = bytes
        .windows(2)
        .rposition(|pair| pair == [0x21, 0xF9])
        .unwrap()
        + 8;
    assert_eq!(bytes[second], 0x2C);
    bytes[second] = 0;
    let (_dir, path) = write(&bytes);
    assert_eq!(frame_count(&path).unwrap(), 1);
    assert_eq!(
        decode_frame(&path, 0).unwrap().to_rgba8().2[..4],
        [255, 0, 0, 255]
    );
}

#[test]
fn bytes_after_the_trailer_are_never_read() {
    let clean = two_frames(&[]);
    let tails: [&[u8]; 3] = [
        b"trailing data",
        &[0x3B, 0x3B],
        &[0x2C, 0x21, 0xF9, 0x04, 0x3B, 0, 0xFF],
    ];
    for tail in tails {
        let mut bytes = clean.clone();
        bytes.extend(tail);
        let (_dir, path) = write(&bytes);
        assert_eq!(frame_count(&path).unwrap(), 2, "{tail:?}");
        assert_eq!(
            decode_frame(&path, 1).unwrap().to_rgba8().2[..4],
            [0, 0, 255, 255]
        );
    }
}
