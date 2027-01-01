use std::path::{Path, PathBuf};

use iqleb_image::{
    decode_frame, decode_frames, decode_from_path, frame_count, frame_decode_concurrency,
    ImageError,
};

#[path = "support/flat_webp.rs"]
mod flat_webp;

fn write(dir: &Path, bytes: &[u8]) -> PathBuf {
    let path = dir.join("canvas.webp");
    std::fs::write(&path, bytes).unwrap();
    path
}

fn undecodable(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
    flat_webp::animation(
        width,
        height,
        &[
            flat_webp::frame(0, 0, 2, 2, pixels),
            flat_webp::frame(0, 0, 2, 2, pixels),
        ],
    )
}

fn plain(width: u32, height: u32) -> Vec<u8> {
    undecodable(width, height, &flat_webp::undecodable_lossless())
}

fn lossy_alpha(width: u32, height: u32) -> Vec<u8> {
    undecodable(width, height, &flat_webp::lossy_with_alpha_placeholder())
}

fn passes_the_memory_check(path: &Path) -> bool {
    !matches!(decode_frame(path, 0), Err(ImageError::NeedsMemory { .. }))
        && !matches!(decode_from_path(path), Err(ImageError::NeedsMemory { .. }))
}

fn assert_refused_alike(path: &Path, case: &str) {
    let decoded = decode_frame(path, 0).unwrap_err();
    let streamed = decode_frames(path, |_| true).unwrap_err();
    let inspected = decode_from_path(path).unwrap_err();
    assert!(
        matches!(decoded, ImageError::NeedsMemory { .. }),
        "{case}: {decoded}"
    );
    assert_eq!(format!("{decoded:?}"), format!("{streamed:?}"), "{case}");
    assert_eq!(format!("{decoded:?}"), format!("{inspected:?}"), "{case}");
}

#[test]
fn an_animated_webp_past_the_ceiling_is_refused_by_convert_as_inspect_refuses_it() {
    let dir = tempfile::tempdir().unwrap();
    for (width, height) in [(8192, 5462), (11_585, 11_585), (16_384, 16_384)] {
        let bytes =
            flat_webp::flat_animation(width, height, &[[200, 40, 40, 255], [40, 200, 40, 255]]);
        assert!(bytes.len() < 400);
        let path = write(dir.path(), &bytes);
        assert_refused_alike(&path, &format!("{width}x{height}"));
    }
}

#[test]
fn an_animated_webp_one_row_past_the_ceiling_is_refused_and_at_it_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), &plain(8192, 5461));
    assert!(passes_the_memory_check(&path));
    let path = write(dir.path(), &plain(8192, 5462));
    assert!(!passes_the_memory_check(&path));
}

#[test]
fn a_lossy_animated_webp_with_alpha_is_charged_its_larger_peak() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), &lossy_alpha(8192, 4369));
    assert!(passes_the_memory_check(&path));
    let path = write(dir.path(), &lossy_alpha(8192, 4370));
    assert!(!passes_the_memory_check(&path));
    let path = write(dir.path(), &plain(8192, 4370));
    assert!(passes_the_memory_check(&path));
}

#[test]
fn an_animated_webp_that_fits_decodes_every_frame_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let colours = [[200, 40, 40, 255], [40, 200, 40, 255], [40, 40, 200, 255]];
    let path = write(dir.path(), &flat_webp::flat_animation(512, 384, &colours));
    assert_eq!(frame_count(&path).unwrap(), 3);
    for (index, colour) in colours.iter().enumerate() {
        let frame = decode_frame(&path, index).unwrap();
        assert_eq!((frame.width(), frame.height()), (512, 384));
        assert_eq!(&frame.to_rgba8().2[..4], colour);
    }
    assert!(decode_from_path(&path).is_ok());
}

#[test]
fn the_concurrent_decodes_of_an_animated_webp_are_limited_to_what_fits_the_ceiling() {
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        (8192, 5461, 1),
        (8192, 5462, 1),
        (6000, 6000, 1),
        (4000, 4000, 2),
        (3000, 3000, 4),
        (2000, 2000, 11),
        (64, 64, 10_922),
    ];
    for (width, height, limit) in cases {
        let path = write(dir.path(), &plain(width, height));
        assert_eq!(frame_decode_concurrency(&path), limit, "{width}x{height}");
    }
    let path = write(dir.path(), &lossy_alpha(4000, 4000));
    assert_eq!(frame_decode_concurrency(&path), 2);
    let path = write(dir.path(), &lossy_alpha(3000, 3000));
    assert_eq!(frame_decode_concurrency(&path), 3);
    let path = write(dir.path(), &lossy_alpha(2000, 2000));
    assert_eq!(frame_decode_concurrency(&path), 8);
}

#[test]
fn only_an_animated_webp_limits_its_concurrent_decodes() {
    let dir = tempfile::tempdir().unwrap();
    let still = dir.path().join("still.webp");
    let mut bytes = Vec::new();
    image::codecs::webp::WebPEncoder::new_lossless(&mut bytes)
        .encode(&[0; 16], 2, 2, image::ExtendedColorType::Rgba8)
        .unwrap();
    std::fs::write(&still, bytes).unwrap();
    assert_eq!(frame_decode_concurrency(&still), usize::MAX);
    assert_eq!(
        frame_decode_concurrency(&dir.path().join("missing.webp")),
        usize::MAX
    );
    let png = dir.path().join("a.png");
    std::fs::write(&png, b"\x89PNG\r\n\x1a\n").unwrap();
    assert_eq!(frame_decode_concurrency(&png), usize::MAX);
}

#[test]
fn a_still_webp_with_an_extended_header_is_not_charged_the_animation_peak() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        &flat_webp::still(8192, 5462, &flat_webp::undecodable_lossless()),
    );
    assert_eq!(frame_decode_concurrency(&path), usize::MAX);
    assert!(!matches!(
        decode_from_path(&path),
        Err(ImageError::NeedsMemory { .. })
    ));
}
