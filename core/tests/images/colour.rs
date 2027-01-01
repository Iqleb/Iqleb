use super::{icc_fixtures, make_test_image, png_chunk};
use crate::common::options::options_for;
use iqleb_core::{convert, OutputFormat};
use std::path::Path;

const PROFILE_NOTE: &str = "Colour profile dropped; colours may shift.";

fn convert_tagged(
    dir: &Path,
    name: &str,
    input: &[u8],
    to: OutputFormat,
) -> (Vec<String>, Vec<u8>) {
    let source = dir.join(name);
    std::fs::write(&source, input).unwrap();
    let output = dir.join(format!("out.{}", to.extension()));
    let report = convert(&source, &output, &options_for(to), |_| {}).expect("an image converts");
    assert_eq!(
        report.note_details.len(),
        report.notes.len(),
        "{:?}",
        report.notes
    );
    (report.notes, std::fs::read(&output).unwrap())
}

#[test]
fn a_profile_that_gif_and_bmp_cannot_store_is_noted() {
    let dir = tempfile::tempdir().unwrap();
    let profile = icc_fixtures::rgb_profile();
    let png = icc_fixtures::tagged_png(image::ExtendedColorType::Rgb8, &profile);
    let jpg = icc_fixtures::tagged_jpeg(&profile);
    for (name, input) in [("tagged.png", &png), ("tagged.jpg", &jpg)] {
        for to in [OutputFormat::Gif, OutputFormat::Bmp] {
            let (notes, output) = convert_tagged(dir.path(), name, input, to);
            assert_eq!(notes, [PROFILE_NOTE], "{name} -> {to:?}");
            assert_eq!(icc_fixtures::profile_of(&output), None);
        }
    }
}

#[test]
fn a_profile_the_target_keeps_adds_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let profile = icc_fixtures::rgb_profile();
    let png = icc_fixtures::tagged_png(image::ExtendedColorType::Rgba8, &profile);
    for to in [
        OutputFormat::Png,
        OutputFormat::Jpeg,
        OutputFormat::Webp,
        OutputFormat::Tiff,
    ] {
        let (notes, output) = convert_tagged(dir.path(), "tagged.png", &png, to);
        let flattening = notes.iter().all(|n| n.starts_with("Flattened"));
        assert!(flattening, "{to:?}: {notes:?}");
        assert_eq!(
            icc_fixtures::profile_of(&output).as_deref(),
            Some(&profile[..])
        );
    }
}

#[test]
fn a_profile_that_does_not_fit_the_output_colour_model_is_noted() {
    let dir = tempfile::tempdir().unwrap();
    let grey = icc_fixtures::tagged_png(image::ExtendedColorType::L8, &icc_fixtures::rgb_profile());
    for to in [OutputFormat::Png, OutputFormat::Tiff, OutputFormat::Jpeg] {
        let (notes, output) = convert_tagged(dir.path(), "grey.png", &grey, to);
        assert_eq!(notes, [PROFILE_NOTE], "{to:?}");
        assert_eq!(icc_fixtures::profile_of(&output), None);
    }
}

#[test]
fn an_untagged_image_converts_to_gif_and_bmp_without_a_profile_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = make_test_image(dir.path());
    let png = std::fs::read(input).unwrap();
    for to in [OutputFormat::Gif, OutputFormat::Bmp] {
        let (notes, output) = convert_tagged(dir.path(), "plain.png", &png, to);
        assert!(notes.is_empty(), "{to:?}: {notes:?}");
        assert_eq!(icc_fixtures::profile_of(&output), None);
    }
}

fn with_chunks(png: &[u8], chunks: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut out = png[..33].to_vec();
    for (kind, data) in chunks {
        out.extend(png_chunk(kind, data));
    }
    out.extend_from_slice(&png[33..]);
    out
}

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

const SRGB_PRIMARIES: [u32; 8] = [31270, 32900, 64000, 33000, 30000, 60000, 15000, 6000];

fn plain_png(dir: &Path) -> Vec<u8> {
    std::fs::read(make_test_image(dir)).unwrap()
}

fn colour_notes(png: &[u8], to: OutputFormat) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    convert_tagged(dir.path(), "tagged.png", png, to).0
}

#[test]
fn png_colour_tags_that_change_how_pixels_are_read_are_noted_for_every_target() {
    let dir = tempfile::tempdir().unwrap();
    let plain = plain_png(dir.path());
    let linear = with_chunks(
        &plain,
        &[
            (b"gAMA", words(&[100_000])),
            (b"cHRM", words(&SRGB_PRIMARIES)),
            (b"sBIT", vec![8, 8, 8]),
            (b"tEXt", b"Comment\0hello".to_vec()),
        ],
    );
    let pq = with_chunks(&plain, &[(b"cICP", vec![9, 16, 0, 1])]);
    let p3 = with_chunks(
        &plain,
        &[(
            b"cHRM",
            words(&[31270, 32900, 68000, 32000, 26500, 69000, 15000, 6000]),
        )],
    );
    for png in [&linear, &pq, &p3] {
        for to in [
            OutputFormat::Png,
            OutputFormat::Jpeg,
            OutputFormat::Webp,
            OutputFormat::Tiff,
            OutputFormat::Bmp,
            OutputFormat::Gif,
        ] {
            assert_eq!(colour_notes(png, to), [PROFILE_NOTE], "{to:?}");
        }
    }
}

#[test]
fn png_colour_tags_that_match_srgb_add_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let plain = plain_png(dir.path());
    let srgb_tags = [
        (b"sRGB", vec![0]),
        (b"gAMA", words(&[45455])),
        (b"cHRM", words(&SRGB_PRIMARIES)),
    ];
    let after_pixels = {
        let end = plain.len() - 12;
        let mut png = plain[..end].to_vec();
        png.extend_from_slice(&with_chunks(&plain[..33], &[(b"cICP", vec![9, 16, 0, 1])])[33..]);
        png.extend_from_slice(&plain[end..]);
        png
    };
    let cases = [
        after_pixels,
        with_chunks(&plain, &[(b"gAMA", words(&[100_000, 100_000]))]),
        with_chunks(&plain, &[(b"gAMA", vec![0, 1, 134])]),
        with_chunks(&plain, &[(b"cHRM", words(&[1, 2, 3, 4]))]),
        with_chunks(&plain, &[]),
        with_chunks(&plain, &srgb_tags[..1]),
        with_chunks(&plain, &srgb_tags),
        with_chunks(&plain, &[(b"gAMA", words(&[45455]))]),
        with_chunks(
            &plain,
            &[
                (b"sBIT", vec![8, 8, 8]),
                (b"tEXt", b"Comment\0hello".to_vec()),
            ],
        ),
    ];
    for png in &cases {
        for to in [OutputFormat::Png, OutputFormat::Jpeg, OutputFormat::Gif] {
            assert!(colour_notes(png, to).is_empty(), "{to:?}");
        }
    }
}

#[test]
fn a_colour_tag_after_a_matching_one_is_still_read() {
    let dir = tempfile::tempdir().unwrap();
    let plain = plain_png(dir.path());
    let srgb_gamma = (b"gAMA", words(&[45455]));
    let srgb_primaries = (b"cHRM", words(&SRGB_PRIMARIES));
    let p3_primaries = (
        b"cHRM",
        words(&[31270, 32900, 68000, 32000, 26500, 69000, 15000, 6000]),
    );
    let pq = (b"cICP", vec![9, 16, 0, 1]);
    let cases = [
        vec![srgb_gamma.clone(), p3_primaries],
        vec![srgb_primaries.clone(), (b"gAMA", words(&[100_000]))],
        vec![srgb_gamma, srgb_primaries, pq.clone()],
        vec![(b"gAMA", words(&[45455; 10])), pq],
    ];
    for chunks in &cases {
        let png = with_chunks(&plain, chunks);
        assert_eq!(colour_notes(&png, OutputFormat::Jpeg), [PROFILE_NOTE]);
    }
}

#[test]
fn png_colour_tag_thresholds_are_one_thousand_units() {
    let dir = tempfile::tempdir().unwrap();
    let plain = plain_png(dir.path());
    let gamma = |value: u32| with_chunks(&plain, &[(b"gAMA", words(&[value]))]);
    let primaries = |index: usize, delta: i64| {
        let mut values = SRGB_PRIMARIES;
        values[index] = (i64::from(values[index]) + delta) as u32;
        with_chunks(&plain, &[(b"cHRM", words(&values))])
    };
    for inside in [
        gamma(44455),
        gamma(46455),
        primaries(0, 1000),
        primaries(7, -1000),
    ] {
        assert!(colour_notes(&inside, OutputFormat::Png).is_empty());
    }
    for outside in [
        gamma(44454),
        gamma(46456),
        primaries(0, 1001),
        primaries(7, -1001),
    ] {
        assert_eq!(colour_notes(&outside, OutputFormat::Png), [PROFILE_NOTE]);
    }
}

#[test]
fn png_colour_tags_leave_the_icc_rule_in_charge_of_the_note() {
    let profile = icc_fixtures::rgb_profile();
    let tagged = icc_fixtures::tagged_png(image::ExtendedColorType::Rgb8, &profile);
    let tags = [(b"cICP", vec![9, 16, 0, 1]), (b"gAMA", words(&[100_000]))];
    let both = with_chunks(&tagged, &tags);
    assert!(colour_notes(&both, OutputFormat::Png).is_empty());
    assert!(colour_notes(&both, OutputFormat::Tiff).is_empty());
    for to in [OutputFormat::Gif, OutputFormat::Bmp] {
        assert_eq!(colour_notes(&both, to), [PROFILE_NOTE], "{to:?}");
    }
}
