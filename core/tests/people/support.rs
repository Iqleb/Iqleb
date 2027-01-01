use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat, SheetSelector};
use serde_json::Value;
use std::path::Path;

pub fn rows(
    dir: &Path,
    name: &str,
    content: impl AsRef<[u8]>,
    table: Option<&str>,
) -> Result<Vec<Value>, IqlebError> {
    let input = crate::common::write_file(dir, name, content);
    let output = dir.join(format!("{name}.out.json"));
    let options = ConvertOptions {
        to: OutputFormat::Json,
        sheet: table.map(|t| t.parse::<SheetSelector>().expect("selector")),
        ..Default::default()
    };
    convert(&input, &output, &options, |_| {})?;
    let parsed: Value =
        serde_json::from_slice(&std::fs::read(output).expect("output")).expect("json");
    Ok(parsed.as_array().expect("array").clone())
}

pub fn crlf(lines: &[&str]) -> String {
    lines.iter().map(|line| format!("{line}\r\n")).collect()
}

pub fn refusal(dir: &Path, name: &str, content: impl AsRef<[u8]>) -> String {
    rows(dir, name, content, None)
        .expect_err("should refuse")
        .to_string()
}
