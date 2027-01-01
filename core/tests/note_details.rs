use crate::common;
use crate::common::options::options_for;

use common::{inspect, write_file};
use iqleb_core::{convert, ConvertReport, NoteDetail, NoteKind, OutputFormat};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn convert_to(input: &Path, to: OutputFormat) -> ConvertReport {
    let output = input.with_file_name(format!("converted.{}", to.extension()));
    let options = options_for(to);
    convert(input, &output, &options, |_| {}).expect("conversion should succeed")
}

fn animated_gif(dir: &Path) -> PathBuf {
    let path = dir.join("anim.gif");
    let mut encoder = image::codecs::gif::GifEncoder::new(std::fs::File::create(&path).unwrap());
    for colour in [[220u8, 30, 30, 255], [30, 220, 30, 255], [30, 30, 220, 255]] {
        let frame = image::RgbaImage::from_pixel(8, 8, image::Rgba(colour));
        encoder.encode_frame(image::Frame::new(frame)).unwrap();
    }
    drop(encoder);
    path
}

fn assert_twins(notes: &[String], details: &[NoteDetail], expected: NoteDetail) {
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(details, [expected], "{notes:?}");
}

#[test]
fn a_wrapped_json_array_names_its_key_in_both_forms() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "api.json",
        r#"{"meta": null, "data": [{"id": 1}, {"id": 2}]}"#,
    );
    let expected = NoteDetail {
        key: Some("data".into()),
        ..NoteDetail::new(NoteKind::JsonWrapper)
    };

    let info = inspect(&input);
    assert!(info.notes[0].contains("'data'"), "{:?}", info.notes);
    assert_twins(&info.notes, &info.note_details, expected.clone());

    let report = convert_to(&input, OutputFormat::Csv);
    assert_twins(&report.notes, &report.note_details, expected.clone());

    let report = convert_to(&input, OutputFormat::Xlsx);
    assert_twins(&report.notes, &report.note_details, expected);
}

#[test]
fn a_late_type_contradiction_names_its_columns_in_both_forms() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("keep,late\n");
    for i in 0..10_000 {
        writeln!(text, "{i},{i}").unwrap();
    }
    writeln!(text, "10000,not-a-number").unwrap();
    let input = write_file(dir.path(), "late.csv", text);

    let report = convert_to(&input, OutputFormat::Parquet);
    assert!(report.notes[0].contains("'late'"), "{:?}", report.notes);
    assert_twins(
        &report.notes,
        &report.note_details,
        NoteDetail {
            columns: vec!["late".into()],
            count: Some(10_000),
            ..NoteDetail::new(NoteKind::TypeRecovery)
        },
    );
}

#[test]
fn an_animation_counts_its_frames_in_both_forms() {
    let dir = tempfile::tempdir().unwrap();
    let input = animated_gif(dir.path());

    let info = inspect(&input);
    assert!(info.notes[0].starts_with("3 frames"), "{:?}", info.notes);
    assert_twins(
        &info.notes,
        &info.note_details,
        NoteDetail {
            count: Some(3),
            ..NoteDetail::new(NoteKind::MultiFrame)
        },
    );

    let report = convert_to(&input, OutputFormat::Png);
    assert!(report.notes[0].contains("3 frames"), "{:?}", report.notes);
    assert_twins(
        &report.notes,
        &report.note_details,
        NoteDetail {
            count: Some(3),
            ..NoteDetail::new(NoteKind::FrameChosen)
        },
    );
}

#[test]
fn flattened_transparency_is_noted_in_both_forms() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("logo.png");
    image::RgbaImage::from_fn(4, 4, |x, _| {
        image::Rgba([0, 0, 0, if x < 2 { 0 } else { 255 }])
    })
    .save(&input)
    .unwrap();

    let report = convert_to(&input, OutputFormat::Jpeg);
    assert!(
        report.notes[0].starts_with("Flattened transparency"),
        "{:?}",
        report.notes
    );
    assert_twins(
        &report.notes,
        &report.note_details,
        NoteDetail::new(NoteKind::TransparencyFlattened),
    );
}

#[test]
fn empty_objects_written_as_text_name_their_columns_in_both_forms() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "rows.jsonl",
        "{\"id\": 1, \"meta\": {}}\n{\"id\": 2, \"meta\": {}}\n",
    );

    let report = convert_to(&input, OutputFormat::Parquet);
    assert!(report.notes[0].contains("'meta'"), "{:?}", report.notes);
    assert_twins(
        &report.notes,
        &report.note_details,
        NoteDetail {
            columns: vec!["meta".into()],
            ..NoteDetail::new(NoteKind::EmptyObjects)
        },
    );
}

#[test]
fn a_document_scope_disclaimer_is_marked_as_one() {
    let dir = tempfile::tempdir().unwrap();
    let markdown = write_file(dir.path(), "notes.md", "# Title\n\nBody.\n");
    let info = inspect(&markdown);
    assert!(
        info.notes[0].starts_with("Bounded semantic Markdown inspection"),
        "{:?}",
        info.notes
    );
    assert_twins(
        &info.notes,
        &info.note_details,
        NoteDetail::new(NoteKind::DocumentScope),
    );
}

#[test]
fn quiet_conversions_carry_no_structured_note() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "plain.csv", "id,name\n1,a\n");
    let report = convert_to(&csv, OutputFormat::Json);
    assert!(report.notes.is_empty(), "{:?}", report.notes);
    assert!(report.note_details.is_empty(), "{:?}", report.note_details);
}
