use crate::common::write_file;
use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};

const EXTENSIONS: &[(&str, OutputFormat)] = &[
    ("csv", OutputFormat::Json),
    ("tsv", OutputFormat::Json),
    ("psv", OutputFormat::Json),
    ("txt", OutputFormat::Json),
    ("json", OutputFormat::Csv),
    ("jsonl", OutputFormat::Csv),
    ("ndjson", OutputFormat::Csv),
    ("xlsx", OutputFormat::Json),
    ("xlsm", OutputFormat::Json),
    ("xls", OutputFormat::Json),
    ("xlsb", OutputFormat::Json),
    ("ods", OutputFormat::Json),
    ("parquet", OutputFormat::Json),
    ("avro", OutputFormat::Json),
    ("orc", OutputFormat::Json),
    ("arrow", OutputFormat::Json),
    ("feather", OutputFormat::Json),
    ("db", OutputFormat::Json),
    ("sqlite", OutputFormat::Json),
    ("sqlite3", OutputFormat::Json),
    ("docx", OutputFormat::Markdown),
    ("pdf", OutputFormat::Docx),
    ("png", OutputFormat::Jpeg),
    ("jpg", OutputFormat::Png),
    ("jpeg", OutputFormat::Png),
    ("jfif", OutputFormat::Png),
    ("gif", OutputFormat::Png),
    ("webp", OutputFormat::Png),
    ("bmp", OutputFormat::Png),
    ("tif", OutputFormat::Png),
    ("tiff", OutputFormat::Png),
];

fn detail_of(extension: &str) -> &'static str {
    match extension {
        "csv" | "tsv" | "psv" | "txt" => " — no header row found",
        "jsonl" | "ndjson" => " — no JSON lines found",
        _ => "",
    }
}

fn assert_empty(error: iqleb_core::IqlebError, input: &std::path::Path, extension: &str) {
    assert_eq!(error.kind(), "empty-input", "{error}");
    assert_eq!(
        error.to_string(),
        format!(
            "'{}' contains no data to convert{}.",
            input.display(),
            detail_of(extension)
        )
    );
}

#[test]
fn a_zero_byte_file_of_every_input_format_is_refused_as_empty_input() {
    for (extension, to) in EXTENSIONS {
        let dir = tempfile::tempdir().unwrap();
        let input = write_file(dir.path(), &format!("zero.{extension}"), []);
        let output = dir.path().join(format!("out.{}", to.extension()));
        let options = ConvertOptions {
            to: *to,
            ..Default::default()
        };

        let error = convert(&input, &output, &options, |_| {}).unwrap_err();
        assert_empty(error, &input, extension);
        assert!(!output.exists(), "{extension} wrote an output");

        if *extension == "txt" {
            continue;
        }
        let error = inspect(&input, None).unwrap_err();
        assert_empty(error, &input, extension);
    }
}

#[test]
fn a_short_non_empty_file_keeps_its_damage_wording() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "one.parquet", b"P");
    let error = inspect(&input, None).unwrap_err();
    assert_eq!(error.kind(), "invalid-data", "{error}");
}

#[test]
fn a_zero_byte_markdown_file_still_converts() {
    for (extension, to) in [
        ("md", OutputFormat::Docx),
        ("markdown", OutputFormat::PlainText),
        ("md", OutputFormat::PlainText),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let input = write_file(dir.path(), &format!("zero.{extension}"), []);
        let output = dir.path().join(format!("out.{}", to.extension()));
        let options = ConvertOptions {
            to,
            ..Default::default()
        };
        convert(&input, &output, &options, |_| {}).expect("an empty Markdown file converts");
        assert!(output.exists());
        inspect(&input, None).expect("an empty Markdown file inspects");
    }
}

#[test]
fn sheet_listings_of_a_zero_byte_workbook_or_database_are_empty_input() {
    for extension in ["xlsx", "ods", "sqlite"] {
        let dir = tempfile::tempdir().unwrap();
        let input = write_file(dir.path(), &format!("zero.{extension}"), []);
        assert_empty(
            iqleb_core::sheet_names(&input).unwrap_err(),
            &input,
            extension,
        );
        assert_empty(iqleb_core::sheets(&input).unwrap_err(), &input, extension);
    }
}

#[test]
fn a_zero_byte_file_is_refused_when_converting_to_a_writer() {
    for (extension, to) in [
        ("parquet", OutputFormat::Csv),
        ("xlsx", OutputFormat::Csv),
        ("avro", OutputFormat::Json),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let input = write_file(dir.path(), &format!("zero.{extension}"), []);
        let options = ConvertOptions {
            to,
            ..Default::default()
        };
        let mut written = Vec::new();
        let error =
            iqleb_core::convert_to_writer(&input, &options, &mut written, |_| {}).unwrap_err();
        assert_empty(error, &input, extension);
        assert!(written.is_empty(), "{extension} wrote bytes");
    }
}

#[cfg(unix)]
#[test]
fn a_character_device_named_like_a_format_is_not_called_empty_by_the_library() {
    let dir = tempfile::tempdir().unwrap();
    let link = dir.path().join("zero.parquet");
    std::os::unix::fs::symlink("/dev/null", &link).unwrap();
    let error = inspect(&link, None).unwrap_err();
    assert_ne!(error.kind(), "empty-input", "{error}");
}
