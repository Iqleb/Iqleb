mod support {
    #[allow(dead_code)]
    pub mod animation_fixtures;
    pub mod flat_webp;
    pub mod limit_message;
}

use std::path::Path;

use iqleb_image::{decode_frame, decode_frames, frame_count, ImageError};
use support::animation_fixtures::apng_declaring;
use support::flat_webp::flat_animation;
use support::limit_message::limit_message;

fn write(name: &str, bytes: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

fn entry_points_agree(path: &Path) -> (String, String) {
    let decoded = limit_message(decode_frame(path, 0).unwrap_err());
    assert_eq!(
        limit_message(decode_frames(path, |_| true).unwrap_err()),
        decoded
    );
    decoded
}

#[test]
fn an_apng_refusal_names_its_decoded_size_and_that_no_setting_raises_it() {
    let (_dir, path) = write("big.png", &apng_declaring(12_000, 12_000));
    let (max_alloc, text) = entry_points_agree(&path);
    assert_eq!(
        limit_message(frame_count(&path).unwrap_err()),
        (max_alloc.clone(), text.clone())
    );
    assert_eq!(max_alloc, "512.0 MiB");
    assert_eq!(
        text,
        "decoding it needs 2746.6 MiB of working memory, above the 512.0 MiB limit; \
         no setting raises it above 1.0 GiB, so only a smaller image fits"
    );
}

#[test]
fn an_animated_webp_refusal_names_its_decoded_size_and_the_budget_that_would_allow_it() {
    let bytes = flat_animation(8192, 8192, &[[200, 40, 40, 255], [40, 200, 40, 255]]);
    let (_dir, path) = write("big.webp", &bytes);
    let (max_alloc, text) = entry_points_agree(&path);
    assert_eq!(max_alloc, "512.0 MiB");
    assert_eq!(
        text,
        "decoding it needs 768.0 MiB of working memory, above the 512.0 MiB limit; \
         IQLEB_MEMORY_BUDGET_MB=2304 or more would allow it"
    );
}

#[test]
fn an_animated_webp_past_the_cap_says_only_a_smaller_image_fits() {
    let bytes = flat_animation(16_383, 16_383, &[[200, 40, 40, 255], [40, 200, 40, 255]]);
    let (_dir, path) = write("huge.webp", &bytes);
    let (max_alloc, text) = entry_points_agree(&path);
    assert_eq!(
        limit_message(frame_count(&path).unwrap_err()),
        (max_alloc, text.clone())
    );
    assert_eq!(
        text,
        "decoding it needs 3071.6 MiB of working memory, above the 512.0 MiB limit; \
         no setting raises it above 1.0 GiB, so only a smaller image fits"
    );
}

fn damaged_animation(side: u32) -> Vec<u8> {
    let mut bytes = flat_animation(side, side, &[[200, 40, 40, 255], [40, 200, 40, 255]]);
    bytes.truncate(bytes.len() - 6);
    bytes
}

#[test]
fn a_damaged_animated_webp_with_a_canvas_past_the_cap_is_refused_for_its_canvas_first() {
    let (_dir, path) = write("huge.webp", &damaged_animation(16_383));
    for error in [
        decode_frame(&path, 0).unwrap_err(),
        decode_frames(&path, |_| true).unwrap_err(),
        frame_count(&path).unwrap_err(),
    ] {
        assert!(matches!(error, ImageError::NeedsMemory { .. }), "{error:?}");
    }
}

#[test]
fn a_damaged_animated_webp_with_a_small_canvas_is_still_invalid() {
    let (_dir, path) = write("small.webp", &damaged_animation(64));
    for error in [
        decode_frame(&path, 0).unwrap_err(),
        decode_frames(&path, |_| true).unwrap_err(),
        frame_count(&path).unwrap_err(),
    ] {
        assert!(
            matches!(error, ImageError::InvalidImage { .. }),
            "{error:?}"
        );
    }
}
