use std::ffi::OsString;
use std::path::PathBuf;

use iqleb_formats::{allowed_outputs, InputFormat, OutputFormat};

use crate::identity;

pub fn offers(input: InputFormat, to: OutputFormat) -> bool {
    let prose_target =
        input == InputFormat::Txt && matches!(to, OutputFormat::Markdown | OutputFormat::Docx);
    to.offered_in_menus() && (prose_target || allowed_outputs(input).contains(&to))
}

pub fn every_input_allows(inputs: &[InputFormat], to: OutputFormat) -> bool {
    inputs.iter().all(|&input| offers(input, to))
}

pub fn has_common_target(inputs: &[InputFormat]) -> bool {
    OutputFormat::ALL
        .iter()
        .any(|&to| every_input_allows(inputs, to))
}

pub fn opens_in_excel(inputs: &[InputFormat]) -> bool {
    matches!(
        inputs,
        [InputFormat::Parquet | InputFormat::Sqlite | InputFormat::Json]
    )
}

pub fn convert_args(paths: &[PathBuf], to: OutputFormat) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec![OsString::from(identity::CONVERT_SILENT_VERB)];
    args.extend(paths.iter().map(|p| p.as_os_str().to_os_string()));
    args.push(OsString::from(identity::CONVERT_TO_FLAG));
    args.push(OsString::from(to.token()));
    args
}

pub fn spawn_groups(
    groups: &[Vec<OsString>],
    mut spawn: impl FnMut(&[OsString]) -> std::io::Result<()>,
) -> Option<std::io::Error> {
    let mut first_failure = None;
    for group in groups {
        if let Err(err) = spawn(group) {
            first_failure.get_or_insert(err);
        }
    }
    first_failure
}
