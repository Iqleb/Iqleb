use std::path::Path;

use crate::convert::ConvertOptions;
use crate::format::{Family, InputFormat, OutputFormat};
use crate::verify::{verify_output, verify_split};
use crate::IqlebError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputCheck {
    Counts,
    Pixels,
    Structure,
}

pub fn structural_output(format: InputFormat, to: OutputFormat) -> bool {
    match to {
        OutputFormat::Docx => matches!(format, InputFormat::Markdown | InputFormat::Pdf),
        OutputFormat::Markdown => matches!(
            format,
            InputFormat::Pdf
                | InputFormat::Docx
                | InputFormat::Odt
                | InputFormat::Epub
                | InputFormat::Fb2
                | InputFormat::Ipynb
                | InputFormat::Html
                | InputFormat::Rtf
                | InputFormat::Rtfd
                | InputFormat::TextClipping
                | InputFormat::PlainText
        ),
        _ => false,
    }
}

pub fn output_check(format: InputFormat, to: OutputFormat) -> Option<OutputCheck> {
    if structural_output(format, to) {
        return Some(OutputCheck::Structure);
    }
    match format.family() {
        Family::Image if to != OutputFormat::Pdf => Some(OutputCheck::Pixels),
        Family::Tabular
            if matches!(
                to,
                OutputFormat::Csv
                    | OutputFormat::Tsv
                    | OutputFormat::Psv
                    | OutputFormat::DelimitedText
                    | OutputFormat::Json
                    | OutputFormat::Jsonl
                    | OutputFormat::Parquet
                    | OutputFormat::Arrow
                    | OutputFormat::Xlsx
            ) =>
        {
            Some(OutputCheck::Counts)
        }
        _ => None,
    }
}

pub fn check_published(
    input: &Path,
    output: &Path,
    format: InputFormat,
    options: &ConvertOptions,
    rows: u64,
) -> Result<(), IqlebError> {
    if options.verify_values || options.verify_structure || format.family() == Family::Image {
        return Ok(());
    }
    if options.split.is_some() && options.to == OutputFormat::Xlsx {
        return verify_split(input, output, rows, options.sheet.as_ref(), &options.csv);
    }
    verify_output(
        input,
        output,
        options.to,
        rows,
        options.sheet.as_ref(),
        &options.csv,
        &options.delimited,
    )
}
