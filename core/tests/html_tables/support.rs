use std::path::{Path, PathBuf};

use iqleb_core::{convert, ConvertOptions, ConvertReport, IqlebError, OutputFormat, SheetSelector};

pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("html_tables")
        .join(name)
}

pub fn staged(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let stem = name.strip_suffix(".html").unwrap_or(name);
    let path = dir.join(format!("{stem}.html-tables"));
    std::fs::write(&path, bytes).unwrap();
    path
}

pub fn staged_fixture(dir: &Path, name: &str) -> PathBuf {
    staged(dir, name, &std::fs::read(fixture(name)).unwrap())
}

pub fn convert_table(
    input: &Path,
    to: OutputFormat,
    table: Option<&str>,
) -> Result<(PathBuf, ConvertReport), IqlebError> {
    let dir = tempfile::tempdir().unwrap().keep();
    let output = dir.join(format!("out.{}", to.extension()));
    let options = ConvertOptions {
        to,
        sheet: table.map(table_selector),
        ..Default::default()
    };
    let report = convert(input, &output, &options, |_| {})?;
    Ok((output, report))
}

fn table_selector(raw: &str) -> SheetSelector {
    raw.parse().expect("infallible")
}

pub fn csv_of(name: &str, table: Option<&str>) -> String {
    let dir = tempfile::tempdir().unwrap();
    let input = staged_fixture(dir.path(), name);
    let (output, _) = convert_table(&input, OutputFormat::Csv, table).unwrap();
    std::fs::read_to_string(output).unwrap()
}

pub fn refusal(input: &Path, table: Option<&str>) -> String {
    convert_table(input, OutputFormat::Csv, table)
        .map(|_| String::new())
        .expect_err("the file should be refused")
        .to_string()
}

pub fn csv_from_html(html: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let input = staged(dir.path(), "inline.html", html.as_bytes());
    let (output, _) = convert_table(&input, OutputFormat::Csv, None).unwrap();
    std::fs::read_to_string(output).unwrap()
}
