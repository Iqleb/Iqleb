use std::path::PathBuf;

use iqleb_image::{decode_from_path, inspect_summary, ColorType};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("support")
        .join("psd")
        .join(name)
}

fn reference(name: &str) -> image::RgbaImage {
    image::open(fixture(&format!("{name}.png")))
        .unwrap()
        .to_rgba8()
}

const WRITTEN: &[(&str, ColorType)] = &[
    ("im-rgb8", ColorType::Rgb8),
    ("im-rgb8-raw", ColorType::Rgb8),
    ("im-rgb8-zip", ColorType::Rgb8),
    ("im-rgb8-icc", ColorType::Rgb8),
    ("im-rgb16", ColorType::Rgb16),
    ("im-rgba8", ColorType::Rgba8),
    ("im-rgba16", ColorType::Rgba16),
    ("im-grey8", ColorType::L8),
    ("im-grey16", ColorType::L16),
    ("im-indexed", ColorType::Rgb8),
    ("im-cmyk8", ColorType::Rgb8),
    ("im-cmyk8-profile", ColorType::Rgb8),
    ("gimp-rgb8", ColorType::Rgb8),
    ("gimp-rgb8-raw", ColorType::Rgb8),
    ("gimp-rgb16", ColorType::Rgb16),
    ("gimp-rgba8", ColorType::Rgba8),
    ("gimp-rgba16", ColorType::Rgba16),
    ("gimp-grey8", ColorType::L8),
    ("gimp-indexed", ColorType::Rgb8),
];

#[test]
fn every_written_composite_matches_the_imagemagick_reading() {
    for &(name, color) in WRITTEN {
        let decoded = decode_from_path(&fixture(&format!("{name}.psd"))).unwrap();
        assert_eq!(decoded.color_type(), color, "{name}");
        let expected = reference(name);
        let (width, height, actual) = decoded.to_rgba8();
        assert_eq!((width, height), expected.dimensions(), "{name}");
        let worst = actual
            .iter()
            .zip(expected.as_raw())
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap();
        assert!(worst <= 1, "{name} differs by {worst}");
    }
}

#[test]
fn inspection_reports_the_decoded_layout_and_one_frame() {
    for &(name, color) in WRITTEN {
        let summary = inspect_summary(&fixture(&format!("{name}.psd")), None).unwrap();
        assert_eq!(
            (
                summary.width,
                summary.height,
                summary.color_type,
                summary.frames
            ),
            (24, 16, color, 1),
            "{name}"
        );
    }
}

#[test]
fn rgb_and_grey_profiles_travel_and_cmyk_profiles_do_not() {
    let rgb = decode_from_path(&fixture("im-rgb8-icc.psd")).unwrap();
    assert_eq!(&rgb.icc_profile().unwrap()[16..20], b"RGB ");
    assert_eq!(rgb.converted_from(), None);
    let cmyk = decode_from_path(&fixture("im-cmyk8-profile.psd")).unwrap();
    assert_eq!(cmyk.icc_profile(), None);
    assert_eq!(cmyk.converted_from(), Some("CMYK"));
    assert_eq!(
        decode_from_path(&fixture("im-rgb8.psd"))
            .unwrap()
            .resolution(),
        None
    );
}

#[test]
fn a_white_blended_composite_comes_back_as_the_picture_gimp_saved() {
    let source = reference("source-rgba");
    let (_, _, actual) = decode_from_path(&fixture("gimp-rgba8.psd"))
        .unwrap()
        .to_rgba8();
    for (got, want) in actual.as_chunks::<4>().0.iter().zip(source.pixels()) {
        assert!(got[3].abs_diff(want[3]) <= 1);
        if want[3] >= 16 {
            let worst = (0..3).map(|c| got[c].abs_diff(want[c])).max().unwrap();
            assert!(worst <= 8, "{got:?} for {want:?}");
        }
    }
}
