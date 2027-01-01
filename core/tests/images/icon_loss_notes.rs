use std::path::{Path, PathBuf};

use iqleb_core::{
    convert_images_to_icon, ConversionCancellation, ConvertOptions, ConvertReport, IqlebError,
    NoteKind, OnExisting, OutputFormat, SheetSelector,
};

use super::gif_stray_bytes::damaged_gif;
use super::raw_builder::{exif, jpeg, with_segment, Raw};
use super::{make_test_image, psd_builder};
use crate::common::write_file;

const ICONS: [OutputFormat; 2] = [OutputFormat::Ico, OutputFormat::Icns];

fn combined(
    inputs: &[PathBuf],
    output: &Path,
    to: OutputFormat,
    sheet: Option<SheetSelector>,
    fail_on_loss: bool,
) -> Result<ConvertReport, IqlebError> {
    let options = ConvertOptions {
        to,
        sheet,
        fail_on_loss,
        ..ConvertOptions::default()
    };
    convert_images_to_icon(
        inputs,
        output,
        &options,
        OnExisting::Replace,
        &ConversionCancellation::default(),
        |_| {},
    )
}

fn count(report: &ConvertReport, kind: NoteKind) -> usize {
    report
        .note_details
        .iter()
        .filter(|detail| detail.kind == kind)
        .count()
}

fn assert_noted_and_refused(inputs: &[PathBuf], to: OutputFormat, kinds: &[NoteKind]) {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join(format!("set.{}", to.extension()));
    let report = combined(inputs, &output, to, None, false).unwrap();
    for kind in kinds {
        assert_eq!(count(&report, *kind), 1, "{to} {kind:?}");
    }
    std::fs::remove_file(&output).unwrap();
    let error = combined(inputs, &output, to, None, true).unwrap_err();
    assert!(
        matches!(&error, IqlebError::FidelityLoss { .. }),
        "{error:?}"
    );
    assert!(!output.exists());
}

fn cmyk(dir: &tempfile::TempDir, name: &str, side: u32) -> PathBuf {
    psd_builder::Psd {
        channels: 4,
        mode: 4,
        ..psd_builder::Psd::rgb(side, side, &vec![120; (side * side * 4) as usize])
    }
    .write(dir, name)
}

fn png(dir: &Path, side: u32) -> PathBuf {
    let path = dir.join(format!("plain-{side}.png"));
    let pixels = vec![200; (side * side * 4) as usize];
    let image = iqleb_image::DecodedImage::from_rgba8(side, side, pixels).unwrap();
    iqleb_image::encode_to_path(&path, &image, iqleb_image::ImageOptions::default()).unwrap();
    path
}

#[test]
fn a_cmyk_picture_in_a_combined_icon_is_noted_and_refused_on_loss() {
    let dir = tempfile::tempdir().unwrap();
    let inputs = [cmyk(&dir, "art.psd", 32), png(dir.path(), 16)];
    for to in ICONS {
        assert_noted_and_refused(&inputs, to, &[NoteKind::ColorModeConverted]);
    }
}

#[test]
fn a_damaged_gif_in_a_combined_icon_is_noted_and_refused_on_loss() {
    let dir = tempfile::tempdir().unwrap();
    let gif = write_file(dir.path(), "probe.gif", damaged_gif());
    let inputs = [gif, make_test_image(dir.path())];
    assert_noted_and_refused(&inputs, OutputFormat::Ico, &[NoteKind::GifBytesSkipped]);
}

#[test]
fn a_camera_raw_in_a_combined_icon_is_noted_and_refused_on_loss() {
    let dir = tempfile::tempdir().unwrap();
    let preview = with_segment(&jpeg(32, 32, 7), &exif(None, Some(65_535), None));
    let raw = Raw {
        sensor: Some((32, 32)),
        ..Raw::new(vec![preview])
    };
    let inputs = [
        write_file(dir.path(), "IMG_0001.dng", raw.bytes()),
        png(dir.path(), 16),
    ];
    for to in ICONS {
        assert_noted_and_refused(
            &inputs,
            to,
            &[NoteKind::RawPreviewOnly, NoteKind::RawPreviewColourUntagged],
        );
    }
}

#[test]
fn two_cmyk_pictures_are_noted_once_each() {
    let dir = tempfile::tempdir().unwrap();
    let inputs = [cmyk(&dir, "a.psd", 32), cmyk(&dir, "b.psd", 16)];
    let output = dir.path().join("set.ico");
    let report = combined(&inputs, &output, OutputFormat::Ico, None, false).unwrap();
    assert_eq!(count(&report, NoteKind::ColorModeConverted), 2);
}

#[test]
fn a_clean_combined_icon_has_no_loss_note() {
    let dir = tempfile::tempdir().unwrap();
    let inputs = [png(dir.path(), 32), png(dir.path(), 16)];
    for to in ICONS {
        let output = dir.path().join(format!("set.{}", to.extension()));
        let sheet = Some(SheetSelector::All);
        let report = combined(&inputs, &output, to, sheet, true).unwrap();
        assert!(report.notes.is_empty(), "{:?}", report.notes);
    }
}
