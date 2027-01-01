use std::path::Path;

use crate::cancel::ConversionCancellation;
use crate::detail::Detail;
use crate::format::{CsvOptions, DelimitedOutputOptions, InputFormat, OutputFormat, SheetSelector};
use crate::{read, IqlebError};

const CRAFTED_SUFFIX: &str =
    " — this is more likely a crafted or corrupted file than a real export";

pub(crate) fn verify_read_failed(output: &Path, error: IqlebError) -> IqlebError {
    match error {
        IqlebError::Cancelled { .. } => error,
        other => {
            let text = other.to_string();
            let detail = match text.split_once(CRAFTED_SUFFIX) {
                Some((reason, _)) => Detail::foreign(format!(
                    "{reason} — Iqleb wrote the output as intended, but it is past a limit its own reader enforces"
                )),
                None => Detail::foreign(text),
            };
            IqlebError::VerifyReadFailed {
                output: output.display().to_string(),
                detail,
            }
        }
    }
}

fn source_counts(
    input: &Path,
    converted_rows: u64,
    sheet: Option<&SheetSelector>,
    csv: &CsvOptions,
) -> Result<(u64, usize), IqlebError> {
    let input_format = InputFormat::from_path(input)?;
    let source = read::open(
        input,
        input_format,
        sheet,
        csv,
        &[],
        read::SchemaScope::Complete(&mut |_| {}),
        &ConversionCancellation::new(),
    )?;
    let rows = match input_format {
        InputFormat::Arrow | InputFormat::Parquet => source.total_rows.unwrap_or(converted_rows),
        _ => converted_rows,
    };
    Ok((rows, source.schema.fields().len()))
}

pub(crate) fn verify_split(
    input: &Path,
    output: &Path,
    converted_rows: u64,
    sheet: Option<&SheetSelector>,
    csv: &CsvOptions,
) -> Result<(), IqlebError> {
    let (expected_rows, expected_columns) = source_counts(input, converted_rows, sheet, csv)?;
    let mut actual_rows = 0;
    let mut actual_columns = expected_columns;
    let cancellation = ConversionCancellation::new();
    read::excel::xlsx_stream::walk_sheets(output, &cancellation, |_, row, cells| {
        if row > 0 {
            actual_rows += 1;
        } else if cells.len() != expected_columns {
            actual_columns = cells.len();
        }
    })
    .map_err(|error| verify_read_failed(output, error))?;
    if actual_rows != expected_rows || actual_columns != expected_columns {
        return Err(IqlebError::VerifyMismatch {
            output: output.display().to_string(),
            expected_rows,
            actual_rows,
            expected_columns,
            actual_columns,
        });
    }
    Ok(())
}

pub fn verify_output(
    input: &Path,
    output: &Path,
    to: OutputFormat,
    expected_rows: u64,
    sheet: Option<&SheetSelector>,
    csv: &CsvOptions,
    delimited: &DelimitedOutputOptions,
) -> Result<(), IqlebError> {
    let (expected_rows, expected_columns) = source_counts(input, expected_rows, sheet, csv)?;

    let output_format = match to {
        OutputFormat::Csv => InputFormat::Csv,
        OutputFormat::Tsv => InputFormat::Tsv,
        OutputFormat::Psv => InputFormat::Psv,
        OutputFormat::DelimitedText => InputFormat::Txt,
        OutputFormat::Json => InputFormat::Json,
        OutputFormat::Jsonl => InputFormat::Jsonl,
        OutputFormat::Parquet => InputFormat::Parquet,
        OutputFormat::Arrow => InputFormat::Arrow,
        OutputFormat::Xlsx => InputFormat::Xlsx,
        _ => InputFormat::from_path(output)?,
    };
    let output_csv = CsvOptions {
        delimiter: delimited.delimiter,
        has_header: delimited.header,
        all_strings: true,
        ..Default::default()
    };
    let no_header_row = !delimited.header;
    let out = match read::open(
        output,
        output_format,
        None,
        &output_csv,
        &[],
        read::SchemaScope::Complete(&mut |_| {}),
        &ConversionCancellation::new(),
    ) {
        Ok(source) => source,
        Err(IqlebError::EmptyInput { .. }) if expected_rows == 0 && no_header_row => {
            return Ok(());
        }
        Err(e) => return Err(verify_read_failed(output, e)),
    };
    let actual_columns = out.schema.fields().len();

    let mut actual_rows: u64 = 0;
    for batch in out.batches {
        actual_rows += batch.map_err(|e| verify_read_failed(output, e))?.num_rows() as u64;
    }

    if actual_rows != expected_rows || actual_columns != expected_columns {
        return Err(IqlebError::VerifyMismatch {
            output: output.display().to_string(),
            expected_rows,
            actual_rows,
            expected_columns,
            actual_columns,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detail::{Ours, Position};

    fn refusal(ours: Ours) -> IqlebError {
        IqlebError::InvalidData {
            path: "out.jsonl".into(),
            expected: Detail::name("JSONL"),
            detail: Detail::ours(ours),
        }
    }

    #[test]
    fn a_reader_limit_on_the_tools_own_output_is_never_called_crafted() {
        let limit = || "16.0 MiB".to_string();
        for ours in [
            Ours::JsonTooManyFields {
                limit: 4_096,
                at: Position::Line(1),
            },
            Ours::JsonSchemaTooLarge {
                limit: limit(),
                at: Position::Line(1),
            },
            Ours::JsonRecordTooLarge {
                limit: limit(),
                at: Position::Line(1),
            },
            Ours::JsonMemberTooLarge {
                key: "k".into(),
                limit: limit(),
            },
            Ours::JsonKeyTooLarge { limit: limit() },
            Ours::NestedCellTooLarge {
                column: "c".into(),
                limit: limit(),
            },
        ] {
            let message = verify_read_failed(Path::new("out.jsonl"), refusal(ours)).to_string();
            assert!(!message.contains("crafted"), "{message}");
            assert!(
                message.contains("past a limit its own reader enforces"),
                "{message}"
            );
        }
    }

    #[test]
    fn other_re_read_failures_keep_their_text() {
        let error = IqlebError::EmptyInput {
            path: "o.csv".into(),
            detail: Detail::foreign("has no rows"),
        };
        let expected = error.to_string();
        let message = verify_read_failed(Path::new("o.csv"), error).to_string();
        assert!(message.contains(&expected), "{message}");
    }
}
