use arrow::array::{Array, AsArray};
use arrow::datatypes::{DataType, Date32Type, Float64Type, TimeUnit, TimestampMicrosecondType};
use chrono::Datelike;
use std::io::{self, Seek, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::first_failure::FirstFailure;
use super::xlsx::{numbers_as_text_note, precision_note, LongNumbers, XLSX_MAX_DATA_ROWS};
use super::{integer_at, Destination};
use crate::cancel::ConversionCancellation;
use crate::error::bounded_name;
use crate::note::columns::counted_columns_note;
use crate::progress::{Progress, ProgressThrottle};
use crate::read::dimensions::{counted, group_digits, ods_content_ceiling};
use crate::read::guard::{human_bytes, memory_budget};
use crate::read::BatchSource;
use crate::{Detail, IqlebError, Note, NoteKind, Ours};

const STRING_CELL: &str = "office:value-type=\"string\"";
const ODS_MAX_COLUMNS: usize = 16_384;
const ODS_MAX_CELL_CHARS: usize = 32_767;
const CHUNK_BYTES: usize = 64 * 1024;

const EMPTY_TEXT_CELL: &str =
    "<table:table-cell office:value-type=\"string\"><text:p/></table:table-cell>";

const MIMETYPE: &str = "application/vnd.oasis.opendocument.spreadsheet";

const NAMESPACES: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" \
xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" \
xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" \
xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" \
xmlns:number=\"urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0\" \
xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\" \
xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\"";

const DATE_PATTERN: &str = "<number:year number:style=\"long\"/><number:text>-</number:text>\
<number:month number:style=\"long\"/><number:text>-</number:text><number:day number:style=\"long\"/>";

const TIME_PATTERN: &str = "<number:text> </number:text><number:hours number:style=\"long\"/>\
<number:text>:</number:text><number:minutes number:style=\"long\"/>\
<number:text>:</number:text><number:seconds number:style=\"long\"/>";

mod sheets;
#[cfg(test)]
pub(super) mod tests;

pub(crate) use sheets::write_text_sheets;

#[derive(Clone, Copy)]
pub(crate) struct Input<'a> {
    pub(crate) path: &'a Path,
    pub(crate) line_of_row: &'a dyn Fn(u64) -> Option<u64>,
}

struct Package<'a, W: Write + Seek> {
    zip: ZipWriter<W>,
    written: u64,
    ceiling: u64,
    dest: &'a Path,
}

impl<W: Write + Seek> Package<'_, W> {
    fn start(&mut self, name: &str, method: CompressionMethod) -> Result<(), IqlebError> {
        let started = self.zip.start_file(
            name,
            SimpleFileOptions::default()
                .compression_method(method)
                .system(zip::System::Unix),
        );
        started.map_err(|e| self.failed(io::Error::other(e)))
    }

    fn put(&mut self, text: &str) -> Result<(), IqlebError> {
        self.written += text.len() as u64;
        if self.written > self.ceiling {
            return Err(too_large(
                self.dest,
                format!(
                    "the table's content.xml would be larger than the {} Iqleb reads back from an ODS file. Convert to CSV, JSONL or Parquet instead.",
                    human_bytes(self.ceiling)
                ),
            ));
        }
        self.raw(text)
    }

    fn raw(&mut self, text: &str) -> Result<(), IqlebError> {
        self.zip
            .write_all(text.as_bytes())
            .map_err(|e| self.failed(e))
    }

    fn failed(&self, error: io::Error) -> IqlebError {
        IqlebError::write_foreign(self.dest, error)
    }

    fn part(&mut self, name: &str, body: &str) -> Result<(), IqlebError> {
        self.start(name, CompressionMethod::Deflated)?;
        self.raw(body)
    }
}

pub(crate) fn check_column_count(columns: usize, display: &Path) -> Result<(), IqlebError> {
    if columns > ODS_MAX_COLUMNS {
        return Err(too_large(
            display,
            format!(
                "ODS output holds at most {} columns; this file has {}. Convert to CSV or Parquet instead.",
                group_digits(ODS_MAX_COLUMNS as u64),
                group_digits(columns as u64)
            ),
        ));
    }
    Ok(())
}

pub(crate) fn write<F: FnMut(Progress)>(
    source: BatchSource,
    input: Input<'_>,
    dest: Destination<'_>,
    progress: &mut ProgressThrottle<F>,
    cancellation: &ConversionCancellation,
) -> Result<Vec<Note>, IqlebError> {
    write_within(
        source,
        input,
        dest,
        progress,
        cancellation,
        content_ceiling(),
    )
}

fn content_ceiling() -> u64 {
    ods_content_ceiling(memory_budget())
}

fn write_within<F: FnMut(Progress)>(
    source: BatchSource,
    input: Input<'_>,
    dest: Destination<'_>,
    progress: &mut ProgressThrottle<F>,
    _cancellation: &ConversionCancellation,
    ceiling: u64,
) -> Result<Vec<Note>, IqlebError> {
    let source = crate::binary::prepare_text(source, input.path);
    let fields = source.schema.fields().clone();
    check_column_count(fields.len(), dest.display)?;
    let file = crate::claim::create_staged(dest.path)
        .map_err(|e| IqlebError::write_error(dest.display, e))?;
    write_to(source, input, dest, progress, ceiling, file)
}

fn write_to<F: FnMut(Progress), W: Write + Seek>(
    source: BatchSource,
    input: Input<'_>,
    dest: Destination<'_>,
    progress: &mut ProgressThrottle<F>,
    ceiling: u64,
    out: W,
) -> Result<Vec<Note>, IqlebError> {
    let mut sink = FirstFailure::uncancellable(out);
    let written = write_package(source, input, dest, progress, ceiling, &mut sink);
    match sink.take_failure() {
        Some(failure) => Err(IqlebError::write_foreign(dest.display, failure)),
        None => written,
    }
}

fn write_package<F: FnMut(Progress), W: Write + Seek>(
    source: BatchSource,
    input: Input<'_>,
    dest: Destination<'_>,
    progress: &mut ProgressThrottle<F>,
    ceiling: u64,
    sink: W,
) -> Result<Vec<Note>, IqlebError> {
    let fields = source.schema.fields().clone();
    let mut package = Package {
        zip: ZipWriter::new(sink),
        written: 0,
        ceiling,
        dest: dest.display,
    };
    package.start("mimetype", CompressionMethod::Stored)?;
    package.raw(MIMETYPE)?;
    package.start("content.xml", CompressionMethod::Deflated)?;
    let mut chunk = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-content {NAMESPACES} office:version=\"1.3\">\
<office:automatic-styles>\
<number:date-style style:name=\"N1\">{DATE_PATTERN}</number:date-style>\
<number:date-style style:name=\"N2\">{DATE_PATTERN}{TIME_PATTERN}</number:date-style>\
<style:style style:name=\"Hdr\" style:family=\"table-cell\"><style:text-properties fo:font-weight=\"bold\"/></style:style>\
<style:style style:name=\"Date\" style:family=\"table-cell\" style:data-style-name=\"N1\"/>\
<style:style style:name=\"Stamp\" style:family=\"table-cell\" style:data-style-name=\"N2\"/>\
</office:automatic-styles><office:body><office:spreadsheet><table:table table:name=\"Sheet1\">"
    );
    if !fields.is_empty() {
        chunk.push_str(&format!(
            "<table:table-column table:number-columns-repeated=\"{}\"/>",
            fields.len()
        ));
    }
    chunk.push_str("<table:table-row>");
    for (col, field) in fields.iter().enumerate() {
        let name = if field.name().is_empty() {
            " "
        } else {
            field.name()
        };
        check_cell_length(input, dest.display, field.name(), col, 0, name)?;
        chunk.push_str("<table:table-cell table:style-name=\"Hdr\" office:value-type=\"string\">");
        push_paragraph(&mut chunk, name, dest.display, field.name())?;
        chunk.push_str("</table:table-cell>");
    }
    chunk.push_str("</table:table-row>");

    let long = LongNumbers::new(input.path, &source.schema);
    let mut as_text: Vec<u64> = fields.iter().map(|_| 0).collect();
    let mut rounded = vec![0u64; fields.len()];
    let mut non_finite = vec![0u64; fields.len()];
    let mut data_rows: u64 = 0;
    for batch in source.batches {
        let batch = batch?;
        data_rows += batch.num_rows() as u64;
        if data_rows > XLSX_MAX_DATA_ROWS {
            return Err(IqlebError::ExcelRowLimit {
                rows: data_rows,
                at_least: true,
            });
        }
        for row in 0..batch.num_rows() {
            chunk.push_str("<table:table-row>");
            let mut nulls = 0usize;
            for (col, field) in fields.iter().enumerate() {
                let array = batch.column(col);
                let column = field.name();
                let mut text = None;
                let digits;
                if array.is_null(row) {
                    nulls += 1;
                    continue;
                }
                let cell = match array.data_type() {
                    DataType::Int64 | DataType::UInt64 => {
                        let value = integer_at(array, row);
                        if long.holds(value) {
                            as_text[col] += 1;
                            digits = value.to_string();
                            text = Some(digits.as_str());
                            STRING_CELL.to_string()
                        } else {
                            rounded[col] += u64::from((value as f64) as i128 != value);
                            float_cell(value as f64)
                        }
                    }
                    DataType::Float64 => {
                        let value = array.as_primitive::<Float64Type>().value(row);
                        if !value.is_finite() {
                            non_finite[col] += 1;
                            nulls += 1;
                            continue;
                        }
                        float_cell(value)
                    }
                    DataType::Boolean => {
                        let value = array.as_boolean().value(row);
                        text = Some(if value { "TRUE" } else { "FALSE" });
                        format!("office:value-type=\"boolean\" office:boolean-value=\"{value}\"")
                    }
                    DataType::Date32 => {
                        let date = crate::nested::render_date32(
                            array.as_primitive::<Date32Type>().value(row),
                            input.path,
                            column,
                        )?;
                        check_year(dest.display, column, date.year(), date.date())?;
                        format!(
                            "table:style-name=\"Date\" office:value-type=\"date\" office:date-value=\"{}\"",
                            date.format("%Y-%m-%d")
                        )
                    }
                    DataType::Timestamp(TimeUnit::Microsecond, None) => {
                        let stamp = crate::nested::render_timestamp_us(
                            array.as_primitive::<TimestampMicrosecondType>().value(row),
                            input.path,
                            column,
                        )?;
                        check_year(
                            dest.display,
                            column,
                            stamp.year(),
                            stamp.format("%Y-%m-%dT%H:%M:%S%.f"),
                        )?;
                        format!(
                            "table:style-name=\"Stamp\" office:value-type=\"date\" office:date-value=\"{}\"",
                            stamp.format("%Y-%m-%dT%H:%M:%S%.f")
                        )
                    }
                    _ => {
                        let value = array.as_string::<i32>().value(row);
                        check_cell_length(input, dest.display, column, col, row + 1, value)?;
                        text = Some(value);
                        as_text[col] += u64::from(long.marked(col) && !value.is_empty());
                        STRING_CELL.to_string()
                    }
                };
                push_nulls(&mut chunk, &mut nulls);
                chunk.push_str("<table:table-cell ");
                chunk.push_str(&cell);
                match text {
                    Some(value) if !value.is_empty() => {
                        chunk.push('>');
                        push_paragraph(&mut chunk, value, dest.display, column)?;
                        chunk.push_str("</table:table-cell>");
                    }
                    Some(_) => chunk.push_str("><text:p/></table:table-cell>"),
                    None => chunk.push_str("/>"),
                }
            }
            if nulls > 0 && nulls == fields.len() {
                chunk.push_str(EMPTY_TEXT_CELL);
                nulls -= 1;
            }
            push_nulls(&mut chunk, &mut nulls);
            chunk.push_str("</table:table-row>");
            if chunk.len() >= CHUNK_BYTES {
                package.put(&chunk)?;
                chunk.clear();
            }
        }
        progress.add(batch.num_rows() as u64);
    }
    chunk.push_str("</table:table></office:spreadsheet></office:body></office:document-content>");
    package.put(&chunk)?;
    drop(chunk);

    package.part("styles.xml", &styles_part())?;
    package.part("meta.xml", &meta_part())?;
    package.part("META-INF/manifest.xml", &manifest_part())?;
    package
        .zip
        .finish()
        .map_err(|e| IqlebError::write_foreign(dest.display, e))?;

    let affected = |counts: Vec<u64>| -> Vec<(String, u64)> {
        fields
            .iter()
            .zip(counts)
            .filter(|(_, count)| *count > 0)
            .map(|(field, count)| (field.name().clone(), count))
            .collect()
    };
    Ok([
        precision_note(
            affected(rounded),
            NoteKind::IntegerPrecision,
            "integer",
            "an ODS number can't hold an integer past 2^53 exactly.",
        ),
        non_finite_note(affected(non_finite)),
        numbers_as_text_note(affected(as_text)),
    ]
    .into_iter()
    .flatten()
    .collect())
}

fn float_cell(value: f64) -> String {
    format!("office:value-type=\"float\" office:value=\"{value}\"")
}

fn push_nulls(chunk: &mut String, nulls: &mut usize) {
    match *nulls {
        0 => {}
        1 => chunk.push_str("<table:table-cell/>"),
        n => chunk.push_str(&format!(
            "<table:table-cell table:number-columns-repeated=\"{n}\"/>"
        )),
    }
    *nulls = 0;
}

fn check_year(
    dest: &Path,
    column: &str,
    year: i32,
    value: impl ToString,
) -> Result<(), IqlebError> {
    if (1..=9999).contains(&year) {
        return Ok(());
    }
    Err(refused(
        dest,
        format!(
            "ODS output supports dates from 0001-01-01 through 9999-12-31; column '{}' contains {value}. Convert to Parquet or Arrow IPC instead.",
            bounded_name(column),
            value = value.to_string().trim_start_matches('+')
        ),
    ))
}

fn refused(dest: &Path, message: String) -> IqlebError {
    IqlebError::WriteFailed {
        path: dest.display().to_string(),
        detail: Detail::ods_refused(message),
    }
}

fn too_large(dest: &Path, message: String) -> IqlebError {
    IqlebError::WriteFailed {
        path: dest.display().to_string(),
        detail: Detail::ours(Ours::OdsOutputTooLarge { message }),
    }
}

fn check_cell_length(
    input: Input<'_>,
    dest: &Path,
    column: &str,
    position: usize,
    row: usize,
    text: &str,
) -> Result<(), IqlebError> {
    if text.len() <= ODS_MAX_CELL_CHARS || text.chars().count() <= ODS_MAX_CELL_CHARS {
        return Ok(());
    }
    let at = (input.line_of_row)(row as u64)
        .map_or_else(|| format!("in row {row}"), |line| format!("on line {line}"));
    Err(too_large(
        dest,
        format!(
            "column {} ('{}') of '{}' has a cell of more than {} characters {at}; ODS output holds at most {} characters per cell, the limit Iqleb mirrors from XLSX. Convert to CSV, JSONL or Parquet instead.",
            position + 1,
            bounded_name(column),
            input.path.display(),
            group_digits(ODS_MAX_CELL_CHARS as u64),
            group_digits(ODS_MAX_CELL_CHARS as u64),
        ),
    ))
}

fn push_paragraph(
    out: &mut String,
    text: &str,
    dest: &Path,
    column: &str,
) -> Result<(), IqlebError> {
    out.push_str("<text:p>");
    let mut chars = text.chars().peekable();
    let mut at_edge = true;
    while let Some(c) = chars.next() {
        match c {
            ' ' => {
                let mut run = 1usize;
                while chars.next_if_eq(&' ').is_some() {
                    run += 1;
                }
                let literal = usize::from(!at_edge && chars.peek().is_some());
                if literal == 1 {
                    out.push(' ');
                }
                match run - literal {
                    0 => {}
                    1 => out.push_str("<text:s/>"),
                    n => out.push_str(&format!("<text:s text:c=\"{n}\"/>")),
                }
            }
            '\t' => out.push_str("<text:tab/>"),
            '\n' => out.push_str("<text:line-break/>"),
            '\r' => out.push_str("&#13;"),
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c if c < ' ' || matches!(c, '\u{FFFE}' | '\u{FFFF}') => {
                return Err(refused(
                    dest,
                    format!(
                        "column '{}' contains U+{:04X}, a character an XML document such as ODS content can't hold. Convert to CSV, JSONL or Parquet instead.",
                        bounded_name(column),
                        c as u32
                    ),
                ));
            }
            c => out.push(c),
        }
        at_edge = false;
    }
    out.push_str("</text:p>");
    Ok(())
}

fn non_finite_note(affected: Vec<(String, u64)>) -> Option<Note> {
    counted_columns_note(affected, NoteKind::NonFiniteEmptied, |total, listed| {
        format!(
            "Wrote {} as empty cells in {listed} — an ODS number can't hold them, and a text cell would turn the column into text.",
            counted(total, "NaN or infinite float")
        )
    })
}

fn styles_part() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-styles {NAMESPACES} office:version=\"1.3\"><office:styles/></office:document-styles>"
    )
}

fn meta_part() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-meta {NAMESPACES} office:version=\"1.3\"><office:meta><meta:creation-date>1980-01-01T00:00:00</meta:creation-date></office:meta></office:document-meta>"
    )
}

fn manifest_part() -> String {
    let entry = |path: &str, version: &str, media: &str| {
        format!(
            "<manifest:file-entry manifest:full-path=\"{path}\"{version} manifest:media-type=\"{media}\"/>"
        )
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><manifest:manifest {NAMESPACES} manifest:version=\"1.3\">{}{}{}{}</manifest:manifest>",
        entry("/", " manifest:version=\"1.3\"", MIMETYPE),
        entry("content.xml", "", "text/xml"),
        entry("styles.xml", "", "text/xml"),
        entry("meta.xml", "", "text/xml"),
    )
}
