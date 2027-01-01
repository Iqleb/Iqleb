use crate::common::options::options_for;
use std::path::{Path, PathBuf};

use iqleb_core::{
    convert, convert_images_to_icon, convert_images_to_pdf, ConversionCancellation, ConvertOptions,
    ConvertReport, OnExisting, OutputFormat, SheetSelector,
};

use super::raw_builder::{jpeg, segment, with_segment, Raw, Tiff};
use super::{animation_fixtures, png_chunk, psd_builder, tiff_fixtures};
use crate::common::write_file;

const MAKE: u16 = 271;
const MODEL: u16 = 272;
const ORIENTATION: u16 = 274;
const SOFTWARE: u16 = 305;
const DATE: u16 = 306;
const EXIF_BLOCK: u16 = 34665;
const PLACE_BLOCK: u16 = 34853;

const TARGETS: [OutputFormat; 12] = [
    OutputFormat::Png,
    OutputFormat::Jpeg,
    OutputFormat::Bmp,
    OutputFormat::Tiff,
    OutputFormat::Webp,
    OutputFormat::Gif,
    OutputFormat::Tga,
    OutputFormat::Pnm,
    OutputFormat::Qoi,
    OutputFormat::Ico,
    OutputFormat::Icns,
    OutputFormat::Pdf,
];

fn exif(tags: &[u16]) -> Vec<u8> {
    let mut tiff = Tiff::new(false);
    let entries: Vec<_> = tags
        .iter()
        .map(|&tag| match tag {
            ORIENTATION => tiff.short(tag, 1),
            EXIF_BLOCK | PLACE_BLOCK => {
                let taken = tiff.ascii(0x9003, "2026:08:14 09:30:00");
                let block = tiff.directory(&[taken], 0);
                tiff.long(tag, block)
            }
            _ => tiff.ascii(tag, "Acme X1"),
        })
        .collect();
    let first = tiff.directory(&entries, 0);
    tiff.first(first);
    tiff.bytes
}

fn camera_exif() -> Vec<u8> {
    exif(&[MAKE, MODEL, ORIENTATION, DATE, EXIF_BLOCK, PLACE_BLOCK])
}

fn photo(exif: &[u8]) -> Vec<u8> {
    let payload = [b"Exif\0\0".as_slice(), exif].concat();
    with_segment(&jpeg(32, 32, 5), &segment(0xE1, &payload))
}

fn png() -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(4, 4)
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

fn with_chunk(png: &[u8], chunk: &[u8], after_pixels: bool) -> Vec<u8> {
    let at = if after_pixels { png.len() - 12 } else { 33 };
    [&png[..at], chunk, &png[at..]].concat()
}

fn run(input: &Path, to: OutputFormat, sheet: Option<SheetSelector>) -> ConvertReport {
    let output = input.with_file_name(format!("out.{}", to.extension()));
    let options = ConvertOptions {
        to,
        sheet,
        fail_on_loss: true,
        ..Default::default()
    };
    let report = convert(input, &output, &options, |_| {})
        .unwrap_or_else(|error| panic!("{} to {to}: {error}", input.display()));
    assert!(output.exists(), "{to}");
    report
}

fn camera_notes(report: &ConvertReport) -> usize {
    report
        .note_details
        .iter()
        .filter(|detail| detail.kind.code() == "cameraDataNotCarried")
        .count()
}

fn noted(input: &Path, to: OutputFormat, sheet: Option<SheetSelector>) -> usize {
    camera_notes(&run(input, to, sheet))
}

#[test]
fn a_photo_says_for_every_target_that_its_camera_date_and_place_are_not_carried() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "photo.jpg", photo(&camera_exif()));
    for to in TARGETS {
        let report = run(&input, to, None);
        assert_eq!(camera_notes(&report), 1, "{to}: {:?}", report.notes);
        assert!(
            report
                .notes
                .iter()
                .any(|note| note.contains("camera, date and place")),
            "{to}: {:?}",
            report.notes
        );
    }
}

#[test]
fn each_camera_date_and_place_tag_counts_on_its_own() {
    let dir = tempfile::tempdir().unwrap();
    for tag in [MAKE, MODEL, DATE, EXIF_BLOCK, PLACE_BLOCK] {
        let input = write_file(dir.path(), "photo.jpg", photo(&exif(&[tag])));
        assert_eq!(noted(&input, OutputFormat::Png, None), 1, "tag {tag}");
    }
}

#[test]
fn a_picture_without_exif_or_without_those_tags_says_nothing() {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes) in [
        ("plain", jpeg(32, 32, 5)),
        ("turned", photo(&exif(&[ORIENTATION]))),
        ("edited", photo(&exif(&[ORIENTATION, SOFTWARE]))),
        ("damaged", photo(b"II*\0\xff\xff\xff\xff")),
    ] {
        let input = write_file(dir.path(), &format!("{name}.jpg"), bytes);
        for to in [OutputFormat::Png, OutputFormat::Jpeg, OutputFormat::Pdf] {
            assert_eq!(noted(&input, to, None), 0, "{name} to {to}");
        }
    }
}

#[test]
fn a_png_is_read_wherever_its_exif_stands() {
    let dir = tempfile::tempdir().unwrap();
    let payload = camera_exif();
    let digits: String = payload.iter().map(|byte| format!("{byte:02x}")).collect();
    let text = format!(
        "Raw profile type exif\0\nexif\n{:8}\n{digits}\n",
        payload.len()
    );
    for (name, chunk) in [
        ("exif", png_chunk(b"eXIf", &payload)),
        ("text", png_chunk(b"tEXt", text.as_bytes())),
    ] {
        for after_pixels in [false, true] {
            let bytes = with_chunk(&png(), &chunk, after_pixels);
            let input = write_file(dir.path(), "photo.png", bytes);
            for to in [OutputFormat::Jpeg, OutputFormat::Pdf] {
                assert_eq!(
                    noted(&input, to, None),
                    1,
                    "{name} after_pixels={after_pixels} to {to}"
                );
            }
        }
    }
    let input = write_file(dir.path(), "plain.png", png());
    assert_eq!(noted(&input, OutputFormat::Jpeg, None), 0);
}

#[test]
fn a_webp_and_every_frame_of_an_animation_are_read() {
    let dir = tempfile::tempdir().unwrap();
    let payload = camera_exif();
    let still = write_file(
        dir.path(),
        "still.webp",
        animation_fixtures::still_webp_with_exif(&payload),
    );
    assert_eq!(noted(&still, OutputFormat::Png, None), 1);
    let turned = write_file(
        dir.path(),
        "turned.webp",
        animation_fixtures::still_webp_with_exif(&exif(&[ORIENTATION])),
    );
    assert_eq!(noted(&turned, OutputFormat::Png, None), 0);
    let animated = write_file(
        dir.path(),
        "animated.webp",
        animation_fixtures::animated_webp_with_exif(&payload),
    );
    let chunk = png_chunk(b"eXIf", &payload);
    let apng = animation_fixtures::apng();
    let before = write_file(dir.path(), "before.png", with_chunk(&apng, &chunk, false));
    let after = write_file(dir.path(), "after.png", with_chunk(&apng, &chunk, true));
    for input in [animated, before, after] {
        for index in [0, 1] {
            let frame = Some(SheetSelector::Index(index));
            assert_eq!(
                noted(&input, OutputFormat::Png, frame),
                1,
                "{} frame {index}",
                input.display()
            );
        }
    }
}

#[test]
fn a_tiff_page_answers_for_itself() {
    let dir = tempfile::tempdir().unwrap();
    let page = |extra: &[(u16, &[u16])]| {
        let tags = [
            [(258, [8, 8, 8].as_slice()), (262, &[2]), (277, &[3])].as_slice(),
            extra,
        ]
        .concat();
        tiff_fixtures::Page::new(1, 1, vec![9, 9, 9], &tags)
    };
    let pages = [page(&[]), page(&[(MAKE, &[0x6341, 0x656d])])];
    let input = write_file(dir.path(), "scan.tiff", tiff_fixtures::build(&pages).0);
    for (index, expected) in [(0, 0), (1, 1)] {
        let sheet = Some(SheetSelector::Index(index));
        assert_eq!(noted(&input, OutputFormat::Png, sheet), expected, "{index}");
    }
    assert_eq!(noted(&input, OutputFormat::Pdf, None), 1);
}

#[test]
fn a_photoshop_file_and_a_camera_raw_are_read() {
    let dir = tempfile::tempdir().unwrap();
    let psd = |resources: Vec<u8>| psd_builder::Psd {
        resources,
        ..psd_builder::Psd::rgb(2, 2, &[7; 12])
    };
    let tagged = psd(psd_builder::resource(1058, &camera_exif())).write(&dir, "tagged.psd");
    assert_eq!(noted(&tagged, OutputFormat::Png, None), 1);
    let plain = psd(Vec::new()).write(&dir, "plain.psd");
    assert_eq!(noted(&plain, OutputFormat::Png, None), 0);

    let photo = Raw {
        exif_size: Some((8, 8)),
        ..Raw::new(vec![jpeg(8, 8, 5)])
    };
    let raw = write_file(dir.path(), "photo.dng", photo.bytes());
    let output = dir.path().join("raw.png");
    let options = options_for(OutputFormat::Png);
    let report = convert(&raw, &output, &options, |_| {}).unwrap();
    assert_eq!(camera_notes(&report), 1, "{:?}", report.notes);
}

#[test]
fn several_pictures_in_one_file_say_it_once() {
    let dir = tempfile::tempdir().unwrap();
    let inputs: Vec<PathBuf> = ["a.jpg", "b.jpg"]
        .map(|name| write_file(dir.path(), name, photo(&camera_exif())))
        .into();
    let output = dir.path().join("album.pdf");
    let options = options_for(OutputFormat::Pdf);
    let report = convert_images_to_pdf(
        &inputs,
        &output,
        &options,
        OnExisting::Replace,
        &ConversionCancellation::new(),
        |_| {},
    )
    .unwrap();
    assert_eq!(camera_notes(&report), 1, "{:?}", report.notes);

    let small = write_file(
        dir.path(),
        "small.jpg",
        with_segment(
            &jpeg(16, 16, 5),
            &segment(0xE1, &[b"Exif\0\0".as_slice(), &camera_exif()].concat()),
        ),
    );
    let output = dir.path().join("app.ico");
    let options = options_for(OutputFormat::Ico);
    let report = convert_images_to_icon(
        &[inputs[0].clone(), small],
        &output,
        &options,
        OnExisting::Replace,
        &ConversionCancellation::new(),
        |_| {},
    )
    .unwrap();
    assert_eq!(camera_notes(&report), 1, "{:?}", report.notes);
}
