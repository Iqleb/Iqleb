use crate::common;
use crate::common::options::options_for;

use common::write_file;
use iqleb_core::{convert, OutputFormat};
use std::path::{Path, PathBuf};

fn wide_csv(dir: &Path, width: usize) -> PathBuf {
    let header = (0..width)
        .map(|i| format!("c{i}"))
        .collect::<Vec<_>>()
        .join("\t");
    let record = vec!["1"; width].join("\t");
    write_file(dir, "wide.tsv", format!("{header}\n{record}\n"))
}

fn advised_formats(message: &str) -> Vec<OutputFormat> {
    message
        .split("Convert to ")
        .nth(1)
        .and_then(|tail| tail.strip_suffix(" instead."))
        .expect("advice sentence")
        .split(" or ")
        .map(|name| match name {
            "CSV" => OutputFormat::Csv,
            "Parquet" => OutputFormat::Parquet,
            other => panic!("unexpected advised format {other}"),
        })
        .collect()
}

#[test]
fn the_xlsx_column_refusal_advises_only_formats_that_accept_the_table() {
    let dir = tempfile::tempdir().unwrap();
    let input = wide_csv(dir.path(), 16_385);
    let options = options_for;
    let err = convert(
        &input,
        &dir.path().join("wide.xlsx"),
        &options(OutputFormat::Xlsx),
        |_| {},
    )
    .unwrap_err();
    assert_eq!(
        err.to_string(),
        "Excel format supports up to 16,384 columns; this file has 16,385 columns. Convert to CSV or Parquet instead."
    );
    let advised = advised_formats(&err.to_string());
    assert!(!advised.is_empty());
    for (n, to) in advised.into_iter().enumerate() {
        let out = dir.path().join(format!("advised{n}"));
        convert(&input, &out, &options(to), |_| {}).unwrap();
        assert!(out.exists());
    }
}
