use std::path::Path;

use serde::Serialize;

use iqleb_core::{CsvOptions, EncodingChoice, InputEncoding, InputFormat, Inspection};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) enum ReadingSource {
    Chosen,
    Declared,
    Detected,
    Default,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) struct ReadingChoice {
    value: String,
    name: String,
    line: String,
}

impl From<EncodingChoice> for ReadingChoice {
    fn from(choice: EncodingChoice) -> Self {
        Self {
            value: choice.encoding.tag().to_owned(),
            name: choice.encoding.to_string(),
            line: choice.line,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) struct TextReading {
    delimiter: Option<String>,
    delimiter_source: ReadingSource,
    encoding: String,
    encoding_source: ReadingSource,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts-export", ts(as = "Option<Vec<ReadingChoice>>", optional))]
    encoding_choices: Vec<ReadingChoice>,
}

fn own_delimiter(format: InputFormat) -> Option<u8> {
    match format {
        InputFormat::Csv => Some(b','),
        InputFormat::Tsv => Some(b'\t'),
        InputFormat::Psv => Some(b'|'),
        _ => None,
    }
}

fn declared_delimiter(path: &Path, csv: &CsvOptions) -> Option<u8> {
    let undetected = CsvOptions {
        delimiter: None,
        detect_delimiter: false,
        fixed_widths: None,
        ..csv.clone()
    };
    let as_csv = iqleb_core::delimiter_in_use(path, InputFormat::Csv, &undetected).ok()??;
    let as_tsv = iqleb_core::delimiter_in_use(path, InputFormat::Tsv, &undetected).ok()??;
    (as_csv == as_tsv).then_some(as_csv)
}

fn delimiter_source(
    path: &Path,
    inspection: &Inspection,
    csv: &CsvOptions,
    delimiter: u8,
) -> ReadingSource {
    if csv.delimiter.is_some() {
        ReadingSource::Chosen
    } else if declared_delimiter(path, csv) == Some(delimiter) {
        ReadingSource::Declared
    } else if own_delimiter(inspection.format)
        .map_or(!inspection.looks_non_tabular, |own| own != delimiter)
    {
        ReadingSource::Detected
    } else {
        ReadingSource::Default
    }
}

fn encoding_source(
    path: &Path,
    format: InputFormat,
    csv: &CsvOptions,
    encoding: InputEncoding,
) -> ReadingSource {
    if csv.encoding.is_some() {
        ReadingSource::Chosen
    } else if iqleb_core::detected_encoding(path, format, csv).is_some() {
        ReadingSource::Detected
    } else if encoding != InputEncoding::Utf8 {
        ReadingSource::Declared
    } else {
        ReadingSource::Default
    }
}

fn undeclared_encoding(
    path: &Path,
    format: InputFormat,
    csv: &CsvOptions,
) -> Option<InputEncoding> {
    let unchosen = CsvOptions {
        encoding: None,
        ..csv.clone()
    };
    let detected = iqleb_core::detected_encoding(path, format, &unchosen)?;
    Some(csv.encoding.unwrap_or(detected))
}

pub(super) fn text_reading(
    path: &Path,
    inspection: &Inspection,
    csv: &CsvOptions,
) -> Option<TextReading> {
    let format = inspection.format;
    let encoding = iqleb_core::encoding_in_use(path, format, csv)
        .or_else(|| undeclared_encoding(path, format, csv))?;
    let delimiter = iqleb_core::delimiter_in_use(path, format, csv)
        .ok()
        .flatten();
    Some(TextReading {
        delimiter: delimiter.map(|found| char::from(found).escape_default().to_string()),
        delimiter_source: delimiter.map_or(ReadingSource::Chosen, |found| {
            delimiter_source(path, inspection, csv, found)
        }),
        encoding: encoding.to_string(),
        encoding_source: encoding_source(path, format, csv, encoding),
        encoding_choices: iqleb_core::encoding_choices(path, format, csv)
            .into_iter()
            .flatten()
            .map(ReadingChoice::from)
            .collect(),
    })
}
