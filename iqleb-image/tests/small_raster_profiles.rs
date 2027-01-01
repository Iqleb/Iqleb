#[path = "support/icc_fixtures.rs"]
#[allow(dead_code)]
mod icc_fixtures;

use icc_fixtures::{rgb_profile, tagged_png};
use image::ExtendedColorType;
use iqleb_image::{decode_from_memory, profile_dropped, EncodeFormat};

#[test]
fn a_colour_profile_is_dropped_by_tga_pnm_and_qoi_and_reported() {
    let decoded = decode_from_memory(&tagged_png(ExtendedColorType::Rgb8, &rgb_profile())).unwrap();
    assert!(decoded.icc_profile().is_some());
    for format in [EncodeFormat::Tga, EncodeFormat::Pnm, EncodeFormat::Qoi] {
        assert!(profile_dropped(format, &decoded), "{format:?}");
    }
    assert!(!profile_dropped(EncodeFormat::Png, &decoded));
}

#[test]
fn no_profile_means_no_note_for_the_new_targets() {
    let decoded = iqleb_image::DecodedImage::from_rgba8(1, 1, vec![1, 2, 3, 4]).unwrap();
    for format in [EncodeFormat::Tga, EncodeFormat::Pnm, EncodeFormat::Qoi] {
        assert!(!profile_dropped(format, &decoded), "{format:?}");
    }
}
