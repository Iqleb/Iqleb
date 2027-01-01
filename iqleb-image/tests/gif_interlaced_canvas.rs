use std::path::PathBuf;

use iqleb_image::{
    decode_for_inspection, decode_frame, decode_from_path, read_header_from_path, ImageError,
};

fn interlaced_covering_frame(side: u16) -> (tempfile::TempDir, PathBuf) {
    let mut out = Vec::new();
    {
        let mut encoder =
            gif::Encoder::new(&mut out, side, side, &[0, 0, 0, 255, 255, 255]).unwrap();
        let pixels = vec![1u8; usize::from(side) * usize::from(side)];
        let mut frame = gif::Frame::from_indexed_pixels(side, side, pixels, None);
        frame.interlaced = true;
        encoder.write_frame(&frame).unwrap();
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("interlaced.gif");
    std::fs::write(&path, out).unwrap();
    (dir, path)
}

fn outcomes(path: &std::path::Path) -> [Result<(), ImageError>; 4] {
    [
        read_header_from_path(path).map(|_| ()),
        decode_for_inspection(path, None).map(|_| ()),
        decode_from_path(path).map(|_| ()),
        decode_frame(path, 0).map(|_| ()),
    ]
}

#[test]
fn an_interlaced_covering_frame_at_the_limit_is_read_by_every_entry_point() {
    let (_dir, path) = interlaced_covering_frame(6688);
    for outcome in outcomes(&path) {
        assert!(outcome.is_ok(), "{outcome:?}");
    }
}

#[test]
fn an_interlaced_covering_frame_past_the_limit_is_refused_by_every_entry_point() {
    let (_dir, path) = interlaced_covering_frame(6689);
    for outcome in outcomes(&path) {
        assert!(
            matches!(outcome, Err(ImageError::NeedsMemory { .. })),
            "{outcome:?}"
        );
    }
}
