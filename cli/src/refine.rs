use std::path::Path;

use iqleb_core::{allowed_outputs, CsvOptions, InputFormat, IqlebError, OutputFormat};

pub(crate) fn refined_format(
    input: &Path,
    format: InputFormat,
    csv: &CsvOptions,
    target: Option<OutputFormat>,
) -> Result<InputFormat, IqlebError> {
    match iqleb_core::refine_format_for(input, format, csv, target) {
        Err(error) if target.is_some_and(|target| refuses(format, target)) => Err(error),
        refined => Ok(iqleb_core::offered_format(
            format,
            refined.unwrap_or(format),
        )),
    }
}

pub(crate) fn refuses(format: InputFormat, target: OutputFormat) -> bool {
    !allowed_outputs(format).contains(&target)
}
