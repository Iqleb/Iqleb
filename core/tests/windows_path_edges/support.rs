pub(super) use crate::common::dirs::names as entries;
use crate::common::options::options_for;
use iqleb_core::{
    convert_on_existing, ConversionCancellation, IqlebError, OnExisting, OutputFormat,
};
use std::path::{Path, PathBuf};

pub(super) const CSV: &str = "a,b\n1,2\n";
pub(super) const JSONL: &str = "{\"a\":1,\"b\":2}\n";
pub(super) const KEPT: &[u8] = b"existing output";

pub(super) fn csv_in(dir: &Path) -> PathBuf {
    let input = dir.join("data.csv");
    std::fs::write(&input, CSV).unwrap();
    input
}

pub(super) fn to_jsonl(
    input: &Path,
    output: &Path,
    on_existing: OnExisting,
) -> Result<(), IqlebError> {
    convert_on_existing(
        input,
        output,
        &options_for(OutputFormat::Jsonl),
        on_existing,
        &ConversionCancellation::new(),
        |_| {},
    )
    .map(drop)
}

pub(super) fn long_dir(base: &Path) -> PathBuf {
    let mut dir = base.to_path_buf();
    while dir.as_os_str().len() < 300 {
        dir.push("a-directory-name-chosen-to-push-past-max-path");
    }
    std::fs::create_dir_all(&dir).expect("create a directory tree past MAX_PATH");
    dir
}
