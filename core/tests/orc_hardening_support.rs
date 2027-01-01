use crate::common::options::options_for;
use crate::orc_support_files::{copy_to, fixture_path};
use iqleb_core::{convert, Inspection, IqlebError, OutputFormat};
use std::path::{Path, PathBuf};

pub(crate) const DAMAGED: &str =
    "the ORC reader could not decode this file; it is probably damaged";

pub(crate) fn staged(folder: &str, name: &str, dir: &Path) -> PathBuf {
    copy_to(dir, &fixture_path(&format!("orc-hardening/{folder}"), name))
}

pub(crate) fn read_fixture(folder: &str, name: &str) -> String {
    std::fs::read_to_string(fixture_path(&format!("orc-hardening/{folder}"), name))
        .expect("read expected output")
}

pub(crate) fn convert_to_text(orc: &Path, to: OutputFormat) -> Result<String, IqlebError> {
    let output = orc.with_extension(to.extension());
    let options = options_for(to);
    convert(orc, &output, &options, |_| {})?;
    Ok(std::fs::read_to_string(output).expect("read converted output"))
}

pub(crate) fn convert_fixture(
    folder: &str,
    name: &str,
    to: OutputFormat,
) -> Result<String, IqlebError> {
    let dir = tempfile::tempdir().expect("create scratch directory");
    convert_to_text(&staged(folder, name, dir.path()), to)
}

pub(crate) fn inspect_fixture(folder: &str, name: &str) -> Result<Inspection, IqlebError> {
    let dir = tempfile::tempdir().expect("create scratch directory");
    iqleb_core::inspect(&staged(folder, name, dir.path()), None)
}

const COLUMN_DAMAGED: &str = "; the file is probably damaged";

pub(crate) fn assert_damaged(error: &IqlebError, what: &str) {
    let text = error.to_string();
    let fields = format!("{:?}", error.fields());
    assert!(
        text.contains(DAMAGED) || text.ends_with(COLUMN_DAMAGED),
        "{what}: {text}"
    );
    assert!(
        fields.contains("orc-undecodable") || fields.contains("orc-column-undecodable"),
        "{what}: {fields}"
    );
}
