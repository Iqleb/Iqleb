use super::*;

#[test]
fn the_budget_is_the_rgba_worst_case_whatever_the_file_says() {
    assert_eq!(estimated_decode_bytes(0, 0), 0);
    assert_eq!(estimated_decode_bytes(1, 1), 4);
    assert_eq!(estimated_decode_bytes(1200, 800), 1200 * 800 * 4);
    assert_eq!(estimated_decode_bytes(64_000, 64_000), 16_384_000_000);
    assert!(estimated_decode_bytes(u32::MAX, u32::MAX) >= MAX_IMAGE_DECODE_BYTES);
}

#[test]
fn check_dimensions_draws_the_line_at_the_budget() {
    let side = 16_384;
    assert_eq!(estimated_decode_bytes(side, side), MAX_IMAGE_DECODE_BYTES);
    assert!(check_dimensions("x.png", side, side).is_ok());
    assert!(check_dimensions("x.png", side, side + 1).is_err());
    assert!(check_dimensions("x.png", 1200, 800).is_ok());
}

#[test]
fn the_rejection_names_the_file_the_dimensions_and_both_sizes() {
    let err = check_dimensions("photo.png", 30_000, 30_000).unwrap_err();
    let message = err.to_string();
    assert!(matches!(err, ImageError::NeedsMemory { .. }));
    assert!(message.contains("photo.png"), "{message}");
    assert!(message.contains("30000×30000"), "{message}");
    assert!(message.contains("3.4 GiB"), "{message}");
    assert!(message.contains("1.0 GiB"), "{message}");
}

#[test]
fn the_axis_cap_is_inclusive_and_names_the_first_axis_over() {
    let side = MAX_IMAGE_DIMENSION;
    assert!(check_dimensions("x.png", side, 1).is_ok());
    assert!(check_dimensions("x.png", 1, side).is_ok());
    for (width, height, axis, size) in [
        (side + 1, 1, ImageAxis::Wide, side + 1),
        (1, side + 1, ImageAxis::Tall, side + 1),
        (65_535, 40_000, ImageAxis::Wide, 65_535),
    ] {
        let err = check_dimensions("strip.png", width, height).unwrap_err();
        assert!(
            matches!(&err, ImageError::AxisTooLarge { axis: a, size: s, .. } if *a == axis && *s == size),
            "{err}"
        );
    }
    let message = check_dimensions("strip.png", 40_000, 1)
        .unwrap_err()
        .to_string();
    assert_eq!(
        message,
        "'strip.png' is 40,000 px wide; Iqleb reads images at most 32,768 px wide and tall"
    );
}

#[test]
fn the_limits_are_the_documented_ones() {
    let limits = decode_limits();
    assert_eq!(limits.max_image_width, Some(MAX_IMAGE_DIMENSION));
    assert_eq!(limits.max_image_height, Some(MAX_IMAGE_DIMENSION));
    assert_eq!(limits.max_alloc, Some(MAX_DECODE_ALLOC_BYTES));
    const { assert!(MAX_DECODE_ALLOC_BYTES < MAX_IMAGE_DECODE_BYTES) };
}

#[test]
fn human_bytes_matches_the_engine_guards_spelling() {
    assert_eq!(human_bytes(0), "0 B");
    assert_eq!(human_bytes(1023), "1023 B");
    assert_eq!(human_bytes(1024), "1.0 KiB");
    assert_eq!(human_bytes(MAX_DECODE_ALLOC_BYTES), "512.0 MiB");
    assert_eq!(human_bytes(MAX_IMAGE_DECODE_BYTES), "1.0 GiB");
}
