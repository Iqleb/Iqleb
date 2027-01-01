#[path = "support/gif_fixtures.rs"]
mod gif_fixtures;

use std::path::{Path, PathBuf};

use gif_fixtures::lzw;
use iqleb_image::{decode_frame, frame_count};

const PIXELS: [u8; 4] = [0, 1, 100, 255];

const GREY: [u8; 16] = [
    0, 0, 0, 255, 1, 1, 1, 255, 100, 100, 100, 255, 255, 255, 255, 255,
];

fn frame(local: &[u8]) -> Vec<u8> {
    sized_frame(local, 4, &PIXELS)
}

fn sized_frame(local: &[u8], width: u8, pixels: &[u8]) -> Vec<u8> {
    let height = (pixels.len() / usize::from(width)) as u8;
    let mut bytes = vec![0x2C, 0, 0, 0, 0, width, 0, height, 0];
    bytes.push(if local.is_empty() { 0 } else { 0x87 });
    bytes.extend(local);
    bytes.push(8);
    for chunk in lzw(pixels).chunks(255) {
        bytes.push(chunk.len() as u8);
        bytes.extend(chunk);
    }
    bytes.push(0);
    bytes
}

fn gif(global: &[u8], frames: &[Vec<u8>]) -> Vec<u8> {
    gif_of(global, (4, 1), frames)
}

fn gif_of(global: &[u8], (width, height): (u8, u8), frames: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = b"GIF89a".to_vec();
    bytes.extend([width, 0, height, 0]);
    bytes.extend([if global.is_empty() { 0 } else { 0xF7 }, 0, 0]);
    bytes.extend(global);
    bytes.extend(frames.concat());
    bytes.push(0x3B);
    bytes
}

fn write(bytes: &[u8]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("probe.gif");
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

fn pixels_of(path: &Path, index: usize) -> Vec<u8> {
    decode_frame(path, index).unwrap().to_rgba8().2
}

#[test]
fn a_gif_without_any_colour_table_reads_each_index_as_that_grey() {
    let (_dir, path) = write(&gif(&[], &[frame(&[])]));
    assert_eq!(frame_count(&path).unwrap(), 1);
    assert_eq!(pixels_of(&path, 0), GREY);
}

#[test]
fn a_frame_without_a_table_after_one_with_a_local_table_reads_grey() {
    let local = [9; 768];
    let (_dir, path) = write(&gif(&[], &[frame(&local), frame(&[])]));
    assert_eq!(frame_count(&path).unwrap(), 2);
    assert_eq!(pixels_of(&path, 0)[..4], [9, 9, 9, 255]);
    assert_eq!(pixels_of(&path, 1), GREY);
}

#[test]
fn a_global_table_still_colours_a_frame_without_a_local_table() {
    let global: Vec<u8> = (0..768).map(|i| if i % 3 == 0 { 7 } else { 0 }).collect();
    let (_dir, path) = write(&gif(&global, &[frame(&[])]));
    assert_eq!(pixels_of(&path, 0)[..8], [7, 0, 0, 255, 7, 0, 0, 255]);
}

#[test]
fn a_gif_without_a_colour_table_larger_than_the_read_buffer_converts() {
    let pixels: Vec<u8> = (0..100 * 100).map(|i| (i % 251) as u8).collect();
    let bytes = gif_of(&[], (100, 100), &[sized_frame(&[], 100, &pixels)]);
    assert!(bytes.len() > 8192);
    let (_dir, path) = write(&bytes);
    assert_eq!(frame_count(&path).unwrap(), 1);
    let decoded = pixels_of(&path, 0);
    let grey: Vec<u8> = pixels.iter().flat_map(|&i| [i, i, i, 255]).collect();
    assert_eq!(decoded, grey);
}
