use std::path::{Path, PathBuf};

use iqleb_core::{
    convert, inspect, inspect_collection, inspect_with, sheet_names, sheets, ConvertOptions,
    CsvOptions, Family, InputFormat, Inspection, IqlebError, OutputFormat, SheetKind,
    SheetSelector, UiType,
};

use super::support::{write_input, zip_of};

fn converted(input: &Path, name: &str, to: OutputFormat) -> PathBuf {
    let output = input.with_file_name(name);
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    convert(input, &output, &options, |_| {}).unwrap();
    output
}

fn inspected(path: &Path, format: InputFormat, family: Family) -> Inspection {
    let inspection = inspect(path, None).unwrap();
    assert_eq!(inspection.format, format);
    assert_eq!(inspection.family, family);
    inspection
}

fn repository_file(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(relative)
}

fn column_shape(inspection: &Inspection) -> Vec<(&str, UiType)> {
    inspection
        .columns
        .iter()
        .map(|column| (column.name.as_str(), column.ui_type))
        .collect()
}

fn two_sheet_workbook(dir: &Path) -> PathBuf {
    let path = dir.join("book.xlsx");
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let first = workbook.add_worksheet().set_name("Fruit").unwrap();
    first.write_string(0, 0, "name").unwrap();
    first.write_string(1, 0, "fig").unwrap();
    let second = workbook.add_worksheet().set_name("Counts").unwrap();
    second.write_string(0, 0, "total").unwrap();
    second.write_number(1, 0, 3.0).unwrap();
    second.write_number(2, 0, 4.0).unwrap();
    workbook.save(&path).unwrap();
    path
}

#[test]
fn a_table_reports_columns_types_statistics_and_a_sample() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_input(dir.path(), "people.csv", b"id,name\n1,ada\n2,\n");
    let parquet = converted(&csv, "people.parquet", OutputFormat::Parquet);

    for (path, format) in [(&csv, InputFormat::Csv), (&parquet, InputFormat::Parquet)] {
        let table = inspected(path, format, Family::Tabular);

        assert_eq!(
            column_shape(&table),
            [("id", UiType::Integer), ("name", UiType::String)]
        );
        assert!(table.columns.iter().all(|c| !c.arrow_type.is_empty()));
        assert_eq!(table.columns[1].stats.null_count, Some(1));
        assert_eq!(table.row_count, Some(2));
        assert_eq!(table.sample[0], [Some("1".into()), Some("ada".into())]);
        assert!(table.stats_scope.complete);
    }
}

#[test]
fn inspect_with_applies_the_caller_csv_dialect() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(dir.path(), "piped.csv", b"a~b\n1~2\n");
    let csv = CsvOptions {
        delimiter: Some(b'~'),
        ..Default::default()
    };

    let table = inspect_with(&input, None, &csv).unwrap();

    assert_eq!(
        column_shape(&table),
        [("a", UiType::Integer), ("b", UiType::Integer)]
    );
}

#[test]
fn a_workbook_lists_its_sheets_and_inspects_the_one_the_caller_selects() {
    let dir = tempfile::tempdir().unwrap();
    let book = two_sheet_workbook(dir.path());

    assert_eq!(sheet_names(&book).unwrap(), ["Fruit", "Counts"]);
    let listed = sheets(&book).unwrap();
    assert_eq!(listed.len(), 2);
    assert!(listed
        .iter()
        .all(|sheet| sheet.kind == SheetKind::Worksheet && !sheet.hidden));

    let selected = inspect(&book, Some(&SheetSelector::Name("Counts".into()))).unwrap();

    assert_eq!(selected.sheet_names, ["Fruit", "Counts"]);
    assert_eq!(selected.inspected_sheet.as_deref(), Some("Counts"));
    assert_eq!(selected.row_count, Some(2));
    assert_eq!(selected.columns[0].name, "total");
}

#[test]
fn selecting_a_missing_sheet_names_the_sheets_that_exist() {
    let dir = tempfile::tempdir().unwrap();
    let book = two_sheet_workbook(dir.path());

    let error = inspect(&book, Some(&SheetSelector::Name("Nuts".into()))).unwrap_err();

    assert!(
        matches!(&error, IqlebError::SheetNotFound { name, available }
            if name == "Nuts" && available.contains("Fruit") && available.contains("Counts")),
        "{error:?}"
    );
}

#[test]
fn an_image_reports_its_size_and_frames() {
    let dir = tempfile::tempdir().unwrap();
    let ppm = write_input(dir.path(), "dots.ppm", b"P3\n2 1\n255\n255 0 0 0 0 255\n");

    let image = inspected(&ppm, InputFormat::Pnm, Family::Image)
        .image
        .unwrap();

    assert_eq!((image.width, image.height, image.frames), (2, 1, 1));
    assert!(!image.color_type.is_empty());
}

#[test]
fn captions_report_cue_count_time_range_and_a_preview() {
    let dir = tempfile::tempdir().unwrap();
    let srt = write_input(
        dir.path(),
        "talk.srt",
        b"1\n00:00:01,000 --> 00:00:02,500\nHello\n\n2\n00:00:03,000 --> 00:00:04,000\nBye\n\n",
    );

    let captions = inspected(&srt, InputFormat::Srt, Family::Subtitle)
        .subtitle
        .unwrap();

    assert_eq!(captions.cues, 2);
    assert_eq!(captions.first_ms, Some(1000));
    assert_eq!(captions.last_ms, Some(4000));
    assert_eq!(captions.first_cues[0].text, "Hello");
}

#[test]
fn an_archive_reports_its_entries_without_extracting_them() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = zip_of(&[("docs/a.txt", "one")]);
    let path = write_input(dir.path(), "bundle.zip", &bytes);

    let archive = inspected(&path, InputFormat::Zip, Family::Archive)
        .archive
        .unwrap();

    assert_eq!(archive.files, 1);
    assert_eq!(archive.declared_bytes, 3);
    assert_eq!(archive.top_level, ["docs"]);
    assert!(!archive.encrypted);
    assert!(archive.single_root);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn documents_and_slides_report_their_structure() {
    let dir = tempfile::tempdir().unwrap();
    let md = write_input(dir.path(), "note.md", b"# Title\n\nBody text.\n");
    let docx = converted(&md, "note.docx", OutputFormat::Docx);
    let mut square = b"P6\n96 96\n255\n".to_vec();
    square.resize(square.len() + 96 * 96 * 3, 128);
    let large = write_input(dir.path(), "square.ppm", &square);
    let jpeg = converted(&large, "dots.jpg", OutputFormat::Jpeg);
    let pdf = converted(&jpeg, "dots.pdf", OutputFormat::Pdf);
    let pptx = converted(&pdf, "dots.pptx", OutputFormat::Pptx);

    let word = inspected(&docx, InputFormat::Docx, Family::Document)
        .document
        .unwrap();
    let pages = inspected(&pdf, InputFormat::Pdf, Family::Document)
        .pdf
        .unwrap();
    let slides = inspected(&pptx, InputFormat::Pptx, Family::Presentation)
        .presentation
        .unwrap();

    assert_eq!(word.headings, 1);
    assert!(word.text_preview.contains("Body text."));
    assert_eq!(pages.pages, 1);
    assert_eq!(slides.slides, 1);
}

#[test]
fn a_video_reports_its_streams_and_duration() {
    let video = inspected(
        &repository_file("tests/fixtures/video/mp4-h264-aac.mp4"),
        InputFormat::Mp4,
        Family::Video,
    )
    .video
    .unwrap();

    assert!(video.duration_seconds.is_some_and(|seconds| seconds > 0.0));
    assert!(!video.remux_targets.is_empty());
    let kinds: Vec<_> = video.streams.iter().map(|stream| stream.kind).collect();
    assert_eq!(kinds, ["video", "audio"]);
    assert!(video.streams[0].width.is_some());
    assert!(video.streams[1].sample_rate.is_some());
}

#[test]
fn a_model_and_a_font_report_their_counts_and_names() {
    let dir = tempfile::tempdir().unwrap();
    let obj = write_input(
        dir.path(),
        "tri.obj",
        b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n",
    );
    let font_path = repository_file("fonts/NotoSans-Regular.ttf");

    let model = inspected(&obj, InputFormat::Obj, Family::Model)
        .model
        .unwrap();
    let font = inspected(&font_path, InputFormat::Ttf, Family::Font)
        .font
        .unwrap();

    assert_eq!((model.triangles, model.vertices), (1, 3));
    assert!(!model.has_normals);
    assert!(font.family.is_some_and(|name| name.contains("Noto Sans")));
    assert!(font.glyph_count.is_some_and(|count| count > 0));
    assert!(!font.tables.is_empty());
}

#[test]
fn inspect_collection_refuses_a_file_that_is_not_a_font_collection() {
    let font = repository_file("fonts/NotoSans-Regular.ttf");

    assert!(inspect_collection(&font).is_err());
}
