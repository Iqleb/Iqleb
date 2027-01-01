use crate::common::ipc_file::ipc_file;
pub(super) use crate::common::options::options_for as options;
pub(super) use crate::common::packages::zip_part as part;
use arrow::array::{ArrayRef, RecordBatch};
use iqleb_core::{convert, OutputFormat};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub(super) const KEPT: &str = "the destination the user already had";

pub(super) fn to_ods(input: &Path) -> (PathBuf, iqleb_core::ConvertReport) {
    let output = input.with_extension("ods");
    let report = convert(input, &output, &options(OutputFormat::Ods), |_| {}).unwrap();
    (output, report)
}

pub(super) fn back_as_rows(ods: &Path) -> Vec<Value> {
    let output = ods.with_extension("back.jsonl");
    convert(ods, &output, &options(OutputFormat::Jsonl), |_| {}).unwrap();
    std::fs::read_to_string(output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

pub(super) fn from_arrow(
    dir: &Path,
    columns: Vec<(&str, ArrayRef)>,
) -> Result<(PathBuf, iqleb_core::ConvertReport), iqleb_core::IqlebError> {
    let input = dir.join("in.arrow");
    let batch = RecordBatch::try_from_iter(columns).unwrap();
    std::fs::write(&input, ipc_file(&batch)).unwrap();
    let output = dir.join("out.ods");
    let report = convert(&input, &output, &options(OutputFormat::Ods), |_| {})?;
    Ok((output, report))
}

pub(super) fn temp_files_in(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".iqleb-tmp"))
        .collect()
}

pub(super) fn refusal(error: &iqleb_core::IqlebError, output: &Path, detail: &str) {
    assert_eq!(
        error.to_string(),
        format!("Failed while writing '{}': {detail}", output.display())
    );
    assert!(!output.exists());
}
