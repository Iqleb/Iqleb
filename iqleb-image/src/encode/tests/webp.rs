use super::*;

#[test]
fn webp_refuses_a_side_past_its_limit_and_accepts_the_limit() {
    assert!(check_target_dimensions(EncodeFormat::Webp, 16_383, 16_383).is_ok());
    for (w, h) in [(16_384, 1), (1, 16_384)] {
        let err = check_target_dimensions(EncodeFormat::Webp, w, h).unwrap_err();
        assert!(err.to_string().contains("16,383"), "{err}");
    }
    assert!(check_target_dimensions(EncodeFormat::Png, 20_000, 1).is_ok());
}

#[test]
fn webp_round_trips_a_side_at_its_limit_in_both_orientations() {
    for (w, h) in [(16_383, 1), (1, 16_383)] {
        let source = DecodedImage::from_rgba8(w, h, vec![200; (w * h * 4) as usize]).unwrap();
        let decoded = encode_decode(EncodeFormat::Webp, &source, ImageOptions::default());
        assert_eq!(rgba(&decoded), rgba(&source), "{w}x{h}");
    }
}

#[test]
fn webp_encodes_losslessly_even_when_lossless_is_not_requested() {
    let source = test_image();
    let (w, h, expected) = rgba(&source);
    for options in [
        ImageOptions::default(),
        ImageOptions::new(90, true).unwrap(),
    ] {
        let decoded = encode_decode(EncodeFormat::Webp, &source, options);
        assert_eq!(rgba(&decoded), (w, h, expected.clone()));
    }
}
