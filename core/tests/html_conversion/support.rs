use crate::common::options::options_for;
pub use crate::common::write_file as stage;
use std::path::{Path, PathBuf};

use iqleb_core::{convert, ConvertReport, IqlebError, OutputFormat};

pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/html")
        .join(name)
}

pub fn run(input: &Path, output: &Path, to: OutputFormat) -> Result<ConvertReport, IqlebError> {
    let options = options_for(to);
    convert(input, output, &options, |_| {})
}

pub fn convert_text(name: &str, to: OutputFormat) -> String {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = directory.path().join(name);
    std::fs::copy(fixture(name), &input).expect("copy fixture");
    let output = directory.path().join(format!("out.{}", to.extension()));
    run(&input, &output, to).expect("conversion succeeds");
    std::fs::read_to_string(output).expect("text output")
}
