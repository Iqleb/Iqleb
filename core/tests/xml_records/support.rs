use std::path::{Path, PathBuf};

use iqleb_core::{convert, ConvertOptions, ConvertReport, IqlebError, OutputFormat, SheetSelector};

pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("xml_records")
        .join(name)
}

pub fn convert_record(
    input: &Path,
    to: OutputFormat,
    record: Option<&str>,
) -> Result<(PathBuf, ConvertReport), IqlebError> {
    let dir = tempfile::tempdir().unwrap().keep();
    let output = dir.join(format!("out.{}", to.extension()));
    let options = ConvertOptions {
        to,
        sheet: record.map(|name| SheetSelector::Name(name.to_owned())),
        ..Default::default()
    };
    let report = convert(input, &output, &options, |_| {})?;
    Ok((output, report))
}

pub fn csv_of(name: &str, record: Option<&str>) -> String {
    let (output, _) = convert_record(&fixture(name), OutputFormat::Csv, record).unwrap();
    std::fs::read_to_string(output).unwrap()
}

pub fn refusal(name: &str, record: Option<&str>) -> String {
    convert_record(&fixture(name), OutputFormat::Csv, record)
        .map(|_| String::new())
        .expect_err("the file should be refused")
        .to_string()
}

pub fn write(dir: &Path, name: &str, text: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path
}
