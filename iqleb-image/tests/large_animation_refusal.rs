#[path = "support/gif_fixtures.rs"]
mod gif_fixtures;
#[path = "support/zero_png.rs"]
#[allow(dead_code)]
mod zero_png;

use std::path::{Path, PathBuf};

use gif_fixtures::solid_frame;
use iqleb_image::{decode_frame, decode_frames, frame_count, read_header_from_path, ImageError};
use zero_png::{chunk, zero_zlib};

fn solid_gif(width: u16, height: u16, frames: usize) -> Vec<u8> {
    let out = solid_frame((width, height), (width, height));
    let (head, rest) = out.split_at(13 + 6);
    let (frame, trailer) = rest.split_at(rest.len() - 1);
    [head, &frame.repeat(frames), trailer].concat()
}

fn solid_apng(width: u32, height: u32, frames: u32) -> Vec<u8> {
    let idat = zero_zlib((1 + u64::from(width)) * u64::from(height));
    let mut header = [width.to_be_bytes(), height.to_be_bytes()].concat();
    header.extend([8, 0, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    out.extend(chunk(b"IHDR", &header));
    out.extend(chunk(b"acTL", &[frames.to_be_bytes(), [0; 4]].concat()));
    let mut sequence = 0u32;
    for index in 0..frames {
        let mut control = sequence.to_be_bytes().to_vec();
        control.extend([width.to_be_bytes(), height.to_be_bytes(), [0; 4], [0; 4]].concat());
        control.extend([0, 1, 0, 10, 0, 0]);
        out.extend(chunk(b"fcTL", &control));
        sequence += 1;
        if index == 0 {
            out.extend(chunk(b"IDAT", &idat));
        } else {
            let data = [sequence.to_be_bytes().to_vec(), idat.clone()].concat();
            out.extend(chunk(b"fdAT", &data));
            sequence += 1;
        }
    }
    out.extend(chunk(b"IEND", &[]));
    out
}

fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn assert_needs_memory(err: ImageError) {
    let message = err.to_string();
    assert!(matches!(err, ImageError::NeedsMemory { .. }), "{message}");
    assert!(message.contains("512.0 MiB"), "{message}");
    assert!(!message.contains("isn't a valid"), "{message}");
}

fn assert_every_decode_path_refuses(path: &Path) {
    assert_needs_memory(decode_frame(path, 0).unwrap_err());
    assert_needs_memory(decode_frames(path, |_| true).unwrap_err());
}

#[test]
fn a_gif_over_the_working_memory_limit_is_refused_by_every_frame_path() {
    let dir = tempfile::tempdir().unwrap();
    for frames in [1, 2] {
        let path = write(dir.path(), "big.gif", &solid_gif(6700, 6700, frames));
        assert_needs_memory(decode_frame(&path, frames - 1).unwrap_err());
        assert_every_decode_path_refuses(&path);
    }
}

#[test]
fn a_gif_under_the_limit_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "ok.gif", &solid_gif(5000, 5000, 1));
    assert_eq!(frame_count(&path).unwrap(), 1);
    let image = decode_frame(&path, 0).unwrap();
    assert_eq!((image.width(), image.height()), (5000, 5000));
}

#[test]
fn an_apng_over_the_working_memory_limit_is_refused_alike_by_inspect_and_convert() {
    let dir = tempfile::tempdir().unwrap();
    for frames in [2, 3] {
        let path = write(dir.path(), "big.png", &solid_apng(6000, 6000, frames));
        let counted = frame_count(&path).unwrap_err();
        let decoded = decode_frame(&path, 0).unwrap_err();
        assert_eq!(counted.to_string(), decoded.to_string());
        assert_needs_memory(counted);
        assert_needs_memory(decode_frame(&path, frames as usize - 1).unwrap_err());
        assert_every_decode_path_refuses(&path);
        assert!(read_header_from_path(&path).is_ok());
    }
}

#[test]
fn an_apng_under_the_limit_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "ok.png", &solid_apng(4000, 4000, 2));
    assert_eq!(frame_count(&path).unwrap(), 2);
    let image = decode_frame(&path, 1).unwrap();
    assert_eq!((image.width(), image.height()), (4000, 4000));
}
