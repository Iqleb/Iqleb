use std::path::Path;

use iqleb_core::{CsvOptions, InputFormat, OutputFormat};

pub(crate) fn is_prose_document(input: &Path, csv: &CsvOptions, to: OutputFormat) -> bool {
    InputFormat::from_path(input)
        .ok()
        .and_then(|format| iqleb_core::refine_format_for(input, format, csv, Some(to)).ok())
        == Some(InputFormat::PlainText)
}

#[cfg(test)]
mod tests;
