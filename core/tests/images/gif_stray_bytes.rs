use crate::common::write_file;
use iqleb_core::{convert, inspect, ConvertOptions, NoteKind, OutputFormat, SheetSelector};
use std::path::{Path, PathBuf};

fn two_frame_gif() -> Vec<u8> {
    let mut bytes = b"GIF89a".to_vec();
    bytes.extend_from_slice(&[2, 0, 1, 0, 0x80, 0, 0, 255, 0, 0, 0, 0, 255]);
    for data in [[0x04, 0x0A], [0x4C, 0x0A]] {
        bytes.extend_from_slice(&[0x21, 0xF9, 4, 0, 0, 0, 0, 0]);
        bytes.extend_from_slice(&[0x2C, 0, 0, 0, 0, 2, 0, 1, 0, 0, 2, 2]);
        bytes.extend_from_slice(&data);
        bytes.push(0);
    }
    bytes.push(0x3B);
    bytes
}

pub(super) fn damaged_gif() -> Vec<u8> {
    let mut bytes = two_frame_gif();
    let second = bytes.iter().rposition(|&byte| byte == 0x2C).unwrap();
    assert_eq!(bytes[second - 8], 0x21);
    bytes[second] = 0;
    bytes
}

fn options(to: OutputFormat, sheet: Option<SheetSelector>) -> ConvertOptions {
    ConvertOptions {
        to,
        sheet,
        ..ConvertOptions::default()
    }
}

fn stray_notes(report: &iqleb_core::ConvertReport) -> Vec<(Option<u64>, String)> {
    report
        .note_details
        .iter()
        .zip(&report.notes)
        .filter(|(detail, _)| detail.kind == NoteKind::GifBytesSkipped)
        .map(|(detail, text)| (detail.count, text.clone()))
        .collect()
}

fn converted(
    dir: &Path,
    bytes: Vec<u8>,
    to: OutputFormat,
    sheet: Option<SheetSelector>,
) -> (PathBuf, iqleb_core::ConvertReport) {
    let input = write_file(dir, "probe.gif", bytes);
    let output = dir.join(if to == OutputFormat::Pdf {
        "probe.pdf"
    } else {
        "probe.png"
    });
    let report = convert(&input, &output, &options(to, sheet), |_| {}).unwrap();
    (output, report)
}

#[test]
fn a_flipped_image_separator_converts_one_frame_and_names_the_skipped_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let (_, report) = converted(dir.path(), damaged_gif(), OutputFormat::Png, None);
    let notes = stray_notes(&report);
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].0, Some(15));
    assert!(notes[0]
        .1
        .contains("15 stray bytes between GIF blocks were skipped"));
}

#[test]
fn the_note_counts_every_skipped_byte_and_reaches_a_pdf_of_every_frame() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = damaged_gif();
    let at = bytes.iter().rposition(|&byte| byte == 0x3B).unwrap();
    bytes.splice(at..at, [0, 0, 0]);
    let (_, report) = converted(
        dir.path(),
        bytes,
        OutputFormat::Pdf,
        Some(SheetSelector::All),
    );
    let notes = stray_notes(&report);
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].0, Some(18));
    assert!(notes[0]
        .1
        .contains("18 stray bytes between GIF blocks were skipped"));
}

#[test]
fn a_clean_gif_converts_without_the_note() {
    let dir = tempfile::tempdir().unwrap();
    for to in [OutputFormat::Png, OutputFormat::Pdf] {
        let (_, report) = converted(dir.path(), two_frame_gif(), to, Some(SheetSelector::All));
        assert!(stray_notes(&report).is_empty(), "{to:?}");
    }
}

#[test]
fn inspecting_a_clean_gif_reports_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "probe.gif", two_frame_gif());
    let info = inspect(&input, None).unwrap();
    assert!(info
        .note_details
        .iter()
        .all(|detail| detail.kind != NoteKind::GifBytesSkipped));
}
