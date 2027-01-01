mod support {
    #[allow(dead_code)]
    pub mod animation_fixtures;
    pub mod flat_webp;
}

use iqleb_image::{decode_frame, inspect_summary, ColorType, ImageError};
use support::animation_fixtures::apng_declaring;
use support::flat_webp::flat_animation;

fn write(name: &str, bytes: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

#[test]
fn inspect_reports_an_apng_canvas_the_decoder_limit_refuses_with_its_frame_count() {
    let (_dir, path) = write("big.png", &apng_declaring(12_000, 12_000));
    assert!(matches!(
        decode_frame(&path, 0),
        Err(ImageError::NeedsMemory { .. })
    ));
    let summary = inspect_summary(&path, None).unwrap();
    assert_eq!((summary.width, summary.height), (12_000, 12_000));
    assert_eq!(summary.color_type, ColorType::Rgba8);
    assert_eq!(summary.frames, 3);
}

#[test]
fn inspect_reports_an_animated_webp_canvas_the_decoder_limit_refuses_with_its_frame_count() {
    let bytes = flat_animation(16_383, 16_383, &[[200, 40, 40, 255], [40, 200, 40, 255]]);
    let (_dir, path) = write("big.webp", &bytes);
    assert!(matches!(
        decode_frame(&path, 0),
        Err(ImageError::NeedsMemory { .. })
    ));
    let summary = inspect_summary(&path, None).unwrap();
    assert_eq!((summary.width, summary.height), (16_383, 16_383));
    assert_eq!(summary.frames, 2);
}

fn gif_with_two_frames(side: u16) -> Vec<u8> {
    let mut out = b"GIF89a".to_vec();
    out.extend(side.to_le_bytes());
    out.extend(side.to_le_bytes());
    out.extend([0x80, 0, 0, 0, 0, 0, 255, 255, 255]);
    for _ in 0..2 {
        out.extend([0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0]);
        out.extend([0x02, 0x02, 0x44, 0x01, 0x00]);
    }
    out.push(0x3B);
    out
}

#[test]
fn inspect_counts_the_frames_of_a_gif_canvas_the_decoder_limit_refuses() {
    let (_dir, path) = write("big.gif", &gif_with_two_frames(12_000));
    assert!(matches!(
        decode_frame(&path, 0),
        Err(ImageError::NeedsMemory { .. })
    ));
    let summary = inspect_summary(&path, None).unwrap();
    assert_eq!((summary.width, summary.height), (12_000, 12_000));
    assert_eq!(summary.frames, 2);
}
