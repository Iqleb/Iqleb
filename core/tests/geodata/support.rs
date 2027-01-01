use std::path::{Path, PathBuf};

use iqleb_core::{
    convert, ConvertOptions, ConvertReport, IqlebError, NoteKind, OutputFormat, SheetSelector,
};

use crate::common::packages::zip_with;

pub struct Staged {
    pub dir: tempfile::TempDir,
    pub input: PathBuf,
}

pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("geodata")
        .join(name)
}

pub fn stage(name: &str) -> Staged {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(name);
    std::fs::copy(fixture(name), &input).unwrap();
    Staged { dir, input }
}

pub fn staged_bytes(name: &str, bytes: &[u8]) -> Staged {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(name);
    std::fs::write(&input, bytes).unwrap();
    Staged { dir, input }
}

pub fn convert_table(
    input: &Path,
    to: OutputFormat,
    table: Option<&str>,
) -> Result<(PathBuf, ConvertReport), IqlebError> {
    let mut output = input.with_extension(to.extension());
    if output == input {
        output = input.with_file_name(format!("converted.{}", to.extension()));
    }
    let options = ConvertOptions {
        to,
        sheet: table.map(|name| SheetSelector::Name(name.to_owned())),
        ..Default::default()
    };
    let report = convert(input, &output, &options, |_| {})?;
    Ok((output, report))
}

pub fn convert_file(
    input: &Path,
    to: OutputFormat,
) -> Result<(PathBuf, ConvertReport), IqlebError> {
    convert_table(input, to, None)
}

pub fn text_of(input: &Path, to: OutputFormat, table: Option<&str>) -> String {
    let (output, _) = convert_table(input, to, table).unwrap();
    std::fs::read_to_string(output).unwrap()
}

pub fn csv_of(name: &str, table: Option<&str>) -> String {
    let staged = stage(name);
    text_of(&staged.input, OutputFormat::Csv, table)
}

pub fn refusal(name: &str, bytes: &[u8]) -> String {
    let staged = staged_bytes(name, bytes);
    convert_file(&staged.input, OutputFormat::Csv)
        .map(|_| String::new())
        .expect_err("the file should be refused")
        .to_string()
}

pub fn dropped_count(report: &ConvertReport) -> Option<u64> {
    report
        .note_details
        .iter()
        .find(|detail| detail.kind == NoteKind::GeodataDropped)
        .and_then(|detail| detail.count)
}

pub fn gpx_lost(body: &str, table: &str) -> Option<u64> {
    let xml = format!(
        r#"<gpx version="1.1" xmlns="http://www.topografix.com/GPX/1/1" xmlns:e="urn:e">{body}</gpx>"#
    );
    let staged = staged_bytes("in.gpx", xml.as_bytes());
    let (_, report) = convert_table(&staged.input, OutputFormat::Csv, Some(table)).unwrap();
    dropped_count(&report)
}

pub fn kmz(entries: &[(&str, impl AsRef<[u8]>)]) -> Vec<u8> {
    let entries: Vec<(&str, &[u8])> = entries
        .iter()
        .map(|(name, text)| (*name, text.as_ref()))
        .collect();
    zip_with(&entries)
}
