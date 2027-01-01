use crate::common::options::options_for;
use std::path::Path;
use std::process::Command;

use image::DynamicImage;
use iqleb_core::OutputFormat;

use super::support::images::*;
use super::support::pdf_reader::*;
use super::support::*;

#[path = "../common/outside_tool.rs"]
mod tool;
use tool::run_tool;

const FOUR_COMPONENTS: &[u8] =
    include_bytes!("../../../iqleb-image/tests/support/raw_samples_four.jpg");

fn photo() -> DynamicImage {
    DynamicImage::ImageRgb8(image::RgbImage::from_fn(48, 40, |x, y| {
        image::Rgb([(x * 5) as u8, (y * 6) as u8, ((x + y) * 3) as u8])
    }))
}

fn segment(marker: u8, data: &[u8]) -> Vec<u8> {
    [
        &[0xFF, marker][..],
        &(data.len() as u16 + 2).to_be_bytes(),
        data,
    ]
    .concat()
}

fn adobe(transform: u8) -> Vec<u8> {
    segment(
        0xEE,
        &[b"Adobe\0\x64\0\0\0\0".as_slice(), &[transform]].concat(),
    )
}

fn named_rgb(markers: &[Vec<u8>]) -> Vec<u8> {
    with_ids(b"RGB", markers)
}

fn with_ids(ids: &[u8; 3], markers: &[Vec<u8>]) -> Vec<u8> {
    let mut jpeg = encoded(&photo(), image::ImageFormat::Jpeg);
    let jfif = jpeg
        .windows(2)
        .position(|pair| pair == [0xFF, 0xE0])
        .unwrap();
    let length = usize::from(u16::from_be_bytes([jpeg[jfif + 2], jpeg[jfif + 3]]));
    jpeg.drain(jfif..jfif + 2 + length);
    let frame = jpeg
        .windows(2)
        .position(|pair| pair == [0xFF, 0xC0])
        .unwrap();
    let scan = jpeg
        .windows(2)
        .position(|pair| pair == [0xFF, 0xDA])
        .unwrap();
    for (index, id) in ids.iter().enumerate() {
        jpeg[frame + 10 + index * 3] = *id;
        jpeg[scan + 5 + index * 2] = *id;
    }
    [&jpeg[..2], &markers.concat(), &jpeg[2..]].concat()
}

fn jfif() -> Vec<u8> {
    segment(0xE0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0")
}

fn embedded(dir: &Path, name: &str, jpeg: &[u8]) -> (String, Vec<u8>, std::path::PathBuf) {
    let input = write(dir, name, jpeg);
    let output = dir.join(format!("{name}.pdf"));
    convert_to_pdf(&input, &output, &pdf_options());
    let pdf = Parsed::read(&output);
    let image = pdf.pages()[0].image;
    (pdf.dictionary(image), pdf.stream(image), output)
}

#[test]
fn rgb_named_components_embed_only_when_libjpeg_reads_rgb() {
    let dir = tempfile::tempdir().unwrap();
    for (name, markers, embeds) in [
        ("bare", vec![], true),
        ("adobe0", vec![adobe(0)], true),
        ("last_adobe", vec![adobe(1), adobe(0)], true),
        ("jfif", vec![jfif()], false),
        ("adobe1", vec![adobe(1)], false),
        ("adobe2", vec![adobe(2)], false),
        ("adobe3", vec![adobe(3)], false),
        ("adobe255", vec![adobe(255)], false),
        ("jfif_adobe0", vec![jfif(), adobe(0)], false),
        ("adobe0_adobe1", vec![adobe(0), adobe(1)], false),
    ] {
        let jpeg = named_rgb(&markers);
        let (dictionary, stream, _) = embedded(dir.path(), &format!("{name}.jpg"), &jpeg);
        assert_eq!(dictionary.contains("/Filter /DCTDecode"), embeds, "{name}");
        if !embeds {
            continue;
        }
        assert!(
            dictionary.contains("/DecodeParms << /ColorTransform 0 >>"),
            "{name}: {dictionary}"
        );
        let marked: Vec<usize> = stream
            .windows(5)
            .enumerate()
            .filter(|(_, window)| window == b"Adobe")
            .map(|(at, _)| at)
            .collect();
        assert_eq!(marked.len(), 1, "{name}");
        assert_eq!(
            stream[marked[0] - 4..=marked[0] + 11],
            [&[0xFF, 0xEE, 0, 14][..], b"Adobe", &[0, 100, 0, 0, 0, 0, 0]].concat(),
            "{name}"
        );
    }
}

#[test]
fn an_adobe_segment_counts_from_its_transform_byte() {
    let dir = tempfile::tempdir().unwrap();
    for (tail, embeds) in [(&[][..], true), (&[1][..], false), (&[1, 0][..], false)] {
        let data = [b"Adobe\0\x64\0\0\0\0".as_slice(), tail].concat();
        let data_length = data.len();
        let jpeg = named_rgb(&[segment(0xEE, &data)]);
        let input = write(dir.path(), &format!("adobe{data_length}.jpg"), &jpeg);
        assert_eq!(
            iqleb_image::jpeg_stream(&input).unwrap().is_some(),
            embeds,
            "{data_length}"
        );
    }
}

#[test]
fn a_jfif_segment_counts_from_its_fourteenth_data_byte() {
    let dir = tempfile::tempdir().unwrap();
    let full = b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0";
    for (length, embeds) in [(13, true), (14, false), (15, false)] {
        let data = [&full[..], &[0, 0][..]].concat();
        let jpeg = named_rgb(&[segment(0xE0, &data[..length])]);
        let input = write(dir.path(), &format!("jfif{length}.jpg"), &jpeg);
        assert_eq!(
            iqleb_image::jpeg_stream(&input).unwrap().is_some(),
            embeds,
            "{length}"
        );
    }
}

#[test]
fn a_frame_with_a_zero_dimension_is_not_embedded() {
    let dir = tempfile::tempdir().unwrap();
    let jpeg = named_rgb(&[]);
    let frame = jpeg
        .windows(2)
        .position(|pair| pair == [0xFF, 0xC0])
        .unwrap();
    for (name, zeroed) in [
        ("both", vec![5, 6, 7, 8]),
        ("height", vec![5, 6]),
        ("width", vec![7, 8]),
    ] {
        let mut broken = jpeg.clone();
        for at in zeroed {
            broken[frame + at] = 0;
        }
        let input = write(dir.path(), &format!("{name}.jpg"), &broken);
        assert!(
            iqleb_image::jpeg_stream(&input).unwrap().is_none(),
            "{name}"
        );
    }
    let intact = write(dir.path(), "intact.jpg", &jpeg);
    assert!(iqleb_image::jpeg_stream(&intact).unwrap().is_some());
}

#[test]
fn files_that_state_their_own_colour_get_no_transform_entry() {
    let dir = tempfile::tempdir().unwrap();
    let jpeg = encoded(&photo(), image::ImageFormat::Jpeg);
    let (dictionary, stream, _) = embedded(dir.path(), "plain.jpg", &jpeg);
    assert!(dictionary.contains("/Filter /DCTDecode"));
    assert!(!dictionary.contains("ColorTransform"));
    assert_eq!(stream, jpeg);
}

#[test]
fn four_component_files_keep_the_pixel_route() {
    let dir = tempfile::tempdir().unwrap();
    let (dictionary, _, _) = embedded(dir.path(), "four.jpg", FOUR_COMPONENTS);
    assert!(!dictionary.contains("DCTDecode"));
}

#[test]
#[ignore = "renders with pdftoppm"]
fn pdftoppm_a_viewer_shows_the_pixels_of_the_png_conversion() {
    let dir = tempfile::tempdir().unwrap();
    let mut fixtures = vec![
        ("bare".to_string(), named_rgb(&[])),
        ("jfif".to_string(), named_rgb(&[jfif()])),
        ("adobe1".to_string(), named_rgb(&[adobe(1)])),
        ("adobe255".to_string(), named_rgb(&[adobe(255)])),
        ("adobe0".to_string(), named_rgb(&[adobe(0)])),
    ];
    for ids in NUMBERED_IDS {
        for (marks, markers) in [
            ("bare", vec![]),
            ("jfif", vec![jfif()]),
            ("adobe1", vec![adobe(1)]),
            ("adobe0", vec![adobe(0)]),
        ] {
            fixtures.push((format!("{ids:?}_{marks}"), with_ids(ids, &markers)));
        }
    }
    for (marks, markers) in [
        ("jfif", vec![jfif()]),
        ("adobe1", vec![adobe(1)]),
        ("adobe0", vec![adobe(0)]),
    ] {
        fixtures.push((format!("lower_{marks}"), with_ids(b"rgb", &markers)));
    }
    for (name, jpeg) in fixtures {
        let input = write(dir.path(), &format!("{name}.jpg"), &jpeg);
        let png = dir.path().join(format!("{name}.png"));
        let options = options_for(OutputFormat::Png);
        iqleb_core::convert(&input, &png, &options, |_| {}).unwrap();
        let (_, _, pdf) = embedded(dir.path(), &format!("{name}.jpg"), &jpeg);
        let stem = dir.path().join(format!("{name}_view"));
        run_tool(
            Command::new("pdftoppm")
                .args([
                    "-png",
                    "-singlefile",
                    "-scale-to-x",
                    "48",
                    "-scale-to-y",
                    "40",
                ])
                .arg(&pdf)
                .arg(&stem),
        );
        let shown = image::open(stem.with_extension("png")).unwrap().to_rgb8();
        let expected = image::open(&png).unwrap().to_rgb8();
        let total: u64 = shown
            .iter()
            .zip(expected.iter())
            .map(|(a, b)| u64::from(a.abs_diff(*b)))
            .sum();
        let mean = total as f64 / shown.len() as f64;
        assert!(mean < 10.0, "{name}: mean difference {mean}");
    }
}

#[test]
fn markers_after_the_first_scan_do_not_change_the_transform() {
    let dir = tempfile::tempdir().unwrap();
    for (name, late, transform) in [
        ("late_adobe", adobe(1), 0),
        ("late_adobe_zero", adobe(0), 0),
        ("late_jfif", jfif(), 0),
    ] {
        let mut jpeg = named_rgb(&[]);
        let end = jpeg.len() - 2;
        jpeg.splice(end..end, late);
        let (dictionary, _, _) = embedded(dir.path(), &format!("{name}.jpg"), &jpeg);
        assert!(
            dictionary.contains(&format!("/DecodeParms << /ColorTransform {transform} >>")),
            "{name}: {dictionary}"
        );
    }
}

const NUMBERED_IDS: [&[u8; 3]; 4] = [&[1, 2, 3], &[3, 2, 1], &[0, 1, 2], b"YBR"];

#[test]
fn ycbcr_ids_read_as_ycbcr_by_libjpeg_but_marked_rgb_use_the_pixel_route() {
    let dir = tempfile::tempdir().unwrap();
    for ids in NUMBERED_IDS {
        let name = format!("{ids:?}");
        let jpeg = with_ids(ids, &[jfif(), adobe(0)]);
        let input = write(dir.path(), &format!("{name}.jpg"), &jpeg);
        assert!(
            iqleb_image::jpeg_stream(&input).unwrap().is_none(),
            "{name}"
        );
        let png = dir.path().join(format!("{name}.png"));
        let options = options_for(OutputFormat::Png);
        iqleb_core::convert(&input, &png, &options, |_| {}).unwrap();
        let (dictionary, stream, _) = embedded(dir.path(), &format!("{name}.jpg"), &jpeg);
        assert!(!dictionary.contains("DCTDecode"), "{name}: {dictionary}");
        let expected = image::open(&png).unwrap().to_rgb8();
        assert_eq!(stream, expected.into_raw(), "{name}");
    }
}

#[test]
fn numbered_ids_embed_unchanged_unless_jfif_meets_adobe_zero() {
    let dir = tempfile::tempdir().unwrap();
    for ids in NUMBERED_IDS {
        for (marks, markers) in [
            ("bare", vec![]),
            ("jfif", vec![jfif()]),
            ("adobe1", vec![adobe(1)]),
            ("adobe0", vec![adobe(0)]),
        ] {
            let name = format!("{ids:?}_{marks}");
            let jpeg = with_ids(ids, &markers);
            let (dictionary, stream, _) = embedded(dir.path(), &format!("{name}.jpg"), &jpeg);
            assert!(dictionary.contains("/Filter /DCTDecode"), "{name}");
            assert!(!dictionary.contains("ColorTransform"), "{name}");
            assert_eq!(stream, jpeg, "{name}");
        }
    }
}

#[test]
fn lowercase_rgb_ids_with_no_markers_use_the_pixel_route() {
    let dir = tempfile::tempdir().unwrap();
    let jpeg = with_ids(b"rgb", &[]);
    let input = write(dir.path(), "lower.jpg", &jpeg);
    assert!(iqleb_image::jpeg_stream(&input).unwrap().is_none());
    let png = dir.path().join("lower.png");
    let options = options_for(OutputFormat::Png);
    iqleb_core::convert(&input, &png, &options, |_| {}).unwrap();
    let (dictionary, stream, _) = embedded(dir.path(), "lower.jpg", &jpeg);
    assert!(!dictionary.contains("DCTDecode"), "{dictionary}");
    let expected = image::open(&png).unwrap().to_rgb8();
    assert_eq!(stream, expected.into_raw());
}

#[test]
fn lowercase_rgb_ids_embed_unchanged_when_a_marker_states_the_colour() {
    let dir = tempfile::tempdir().unwrap();
    for (marks, markers) in [
        ("jfif", vec![jfif()]),
        ("adobe1", vec![adobe(1)]),
        ("adobe0", vec![adobe(0)]),
    ] {
        let jpeg = with_ids(b"rgb", &markers);
        let (dictionary, stream, _) = embedded(dir.path(), &format!("lower_{marks}.jpg"), &jpeg);
        assert!(dictionary.contains("/Filter /DCTDecode"), "{marks}");
        assert_eq!(stream, jpeg, "{marks}");
    }
}
