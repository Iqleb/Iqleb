#[path = "support/icc_fixtures.rs"]
#[allow(dead_code)]
mod icc_fixtures;

use icc_fixtures::{icc_profile, profile_of, rgb_profile, tagged_jpeg, tagged_png};
use image::ExtendedColorType;
use iqleb_image::{decode_from_memory, encode_to_memory, EncodeFormat, ImageOptions};

const TARGETS: [EncodeFormat; 4] = [
    EncodeFormat::Png,
    EncodeFormat::Jpeg,
    EncodeFormat::Webp,
    EncodeFormat::Tiff,
];

fn damaged_profiles() -> Vec<(&'static str, Vec<u8>)> {
    let valid = rgb_profile();
    let mut no_signature = valid.clone();
    no_signature[36..40].copy_from_slice(b"xxxx");
    let mut wrong_size = valid.clone();
    wrong_size[0..4].copy_from_slice(&99_999_999u32.to_be_bytes());
    let mut short_size = valid.clone();
    short_size[0..4].copy_from_slice(&((valid.len() - 4) as u32).to_be_bytes());
    let mut cut_tag = valid.clone();
    cut_tag[0..4].copy_from_slice(&((valid.len() - 20) as u32).to_be_bytes());
    vec![
        ("cut to 200 bytes", valid[..200].to_vec()),
        ("cut to 60 bytes", valid[..60].to_vec()),
        ("cut to 127 bytes", valid[..127].to_vec()),
        ("no acsp signature", no_signature),
        ("size field too large", wrong_size),
        ("size field too small", short_size),
        ("size field cutting into the tag data", cut_tag),
    ]
}

fn valid_profiles() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("rgb", rgb_profile()),
        ("gray", icc_profile(b"GRAY")),
        ("cmyk", icc_profile(b"CMYK")),
    ]
}

fn converted(input: &[u8], format: EncodeFormat) -> Vec<u8> {
    encode_to_memory(
        format,
        &decode_from_memory(input).unwrap(),
        ImageOptions::default(),
    )
    .unwrap()
}

#[test]
fn a_damaged_profile_is_not_carried_from_a_png_or_jpeg_to_any_target() {
    for (name, profile) in damaged_profiles() {
        let inputs = [
            ("png", tagged_png(ExtendedColorType::Rgb8, &profile)),
            ("jpeg", tagged_jpeg(&profile)),
        ];
        for (kind, input) in inputs {
            assert_eq!(
                decode_from_memory(&input).unwrap().icc_profile(),
                None,
                "{name} in {kind}"
            );
            for format in TARGETS {
                assert_eq!(
                    profile_of(&converted(&input, format)),
                    None,
                    "{name} in {kind} -> {format:?}"
                );
            }
        }
    }
}

#[test]
fn a_valid_profile_of_any_colour_space_is_read_byte_for_byte() {
    for (name, profile) in valid_profiles() {
        let input = tagged_jpeg(&profile);
        assert_eq!(
            decode_from_memory(&input).unwrap().icc_profile(),
            Some(&profile[..]),
            "{name}"
        );
    }
}

#[test]
fn a_profile_of_exactly_the_header_size_is_read_and_one_byte_less_is_not() {
    let mut header = rgb_profile()[..128].to_vec();
    header[..4].copy_from_slice(&128u32.to_be_bytes());
    let input = tagged_jpeg(&header);
    assert_eq!(
        decode_from_memory(&input).unwrap().icc_profile(),
        Some(&header[..])
    );

    let mut short = header[..127].to_vec();
    short[..4].copy_from_slice(&127u32.to_be_bytes());
    let input = tagged_jpeg(&short);
    assert_eq!(decode_from_memory(&input).unwrap().icc_profile(), None);
}
