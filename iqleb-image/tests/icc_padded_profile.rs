#[path = "support/icc_fixtures.rs"]
#[allow(dead_code)]
mod icc_fixtures;

use icc_fixtures::{profile_of, rgb_profile, tagged_jpeg, tagged_png};
use image::ExtendedColorType;
use iqleb_image::{decode_from_memory, encode_to_memory, EncodeFormat, ImageOptions};

fn padded(extra: usize) -> Vec<u8> {
    let mut profile = rgb_profile();
    profile.resize(profile.len() + extra, 0);
    profile
}

fn too_large() -> Vec<u8> {
    let mut profile = rgb_profile();
    let declared = profile.len() as u32 + 4;
    profile[..4].copy_from_slice(&declared.to_be_bytes());
    profile
}

#[test]
fn a_profile_padded_after_its_declared_size_is_carried_at_its_declared_size() {
    let valid = rgb_profile();
    for extra in [1, 4, 512] {
        for input in [
            tagged_jpeg(&padded(extra)),
            tagged_png(ExtendedColorType::Rgb8, &padded(extra)),
        ] {
            let decoded = decode_from_memory(&input).unwrap();
            assert_eq!(decoded.icc_profile(), Some(&valid[..]), "padded by {extra}");
            for format in [EncodeFormat::Png, EncodeFormat::Jpeg, EncodeFormat::Tiff] {
                let output = encode_to_memory(format, &decoded, ImageOptions::default()).unwrap();
                assert_eq!(
                    profile_of(&output).as_deref(),
                    Some(&valid[..]),
                    "{format:?}"
                );
            }
        }
    }
}

#[test]
fn a_size_field_larger_than_the_data_stays_dropped() {
    for input in [
        tagged_jpeg(&too_large()),
        tagged_png(ExtendedColorType::Rgb8, &too_large()),
    ] {
        assert_eq!(decode_from_memory(&input).unwrap().icc_profile(), None);
    }
}

#[test]
fn a_size_field_ending_inside_the_tag_count_stays_dropped() {
    for declared in [128u32, 130, 131] {
        let mut cut = rgb_profile();
        cut[..4].copy_from_slice(&declared.to_be_bytes());
        assert_eq!(
            decode_from_memory(&tagged_jpeg(&cut))
                .unwrap()
                .icc_profile(),
            None,
            "declared {declared}"
        );
    }
}
