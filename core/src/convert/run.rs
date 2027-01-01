use std::path::Path;

use super::scan::scan_bytes;
use super::{pipelined, ConvertOptions, OnExisting, SheetReport, TempOutput};
use crate::cancel::{self, ConversionCancellation};
use crate::format::{ColumnType, CsvOptions, InputFormat, OutputFormat, SheetSelector};
use crate::note::Note;
use crate::progress::{DiscoveryProgress, Progress, ProgressThrottle};
use crate::{read, write, IqlebError};

enum Expected {
    Values(crate::value_verify::SharedDigest),
    Split(crate::value_verify::split::SharedSplitDigest),
}

pub(super) struct Written {
    pub(super) rows: u64,
    pub(super) notes: Vec<Note>,
    pub(super) sheets: Vec<SheetReport>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run_once(
    input: &Path,
    output: &Path,
    options: &ConvertOptions,
    on_existing: OnExisting,
    format: InputFormat,
    force_string: &[String],
    input_bytes: u64,
    cancellation: &ConversionCancellation,
    mut progress: impl FnMut(Progress),
) -> Result<Written, IqlebError> {
    let scan = scan_bytes(format, input_bytes);
    let mut discovery = DiscoveryProgress::new(&mut progress, input_bytes + scan);
    if delimited(format) {
        if let Some(columns) = read::csv::declared_header_columns(input, format, &options.csv) {
            write::check_target_columns(options.to, columns, output)?;
        }
    }
    if matches!(options.to, OutputFormat::Xlsx | OutputFormat::Ods)
        && (options.split.is_none() || options.to == OutputFormat::Ods)
        && read::csv::surely_holds_more_rows(
            input,
            format,
            &options.csv,
            write::xlsx::XLSX_MAX_DATA_ROWS,
            cancellation,
        )
    {
        return Err(IqlebError::ExcelRowLimit {
            rows: write::xlsx::XLSX_MAX_DATA_ROWS + 1,
            at_least: true,
        });
    }
    let source = open_table(
        (input, format, options.to),
        options.sheet.as_ref(),
        &options.csv,
        force_string,
        &mut |bytes| discovery.report(bytes),
        cancellation,
    )?;
    cancellation.checkpoint(input, cancel::PLANNING)?;
    let lines_from = lines_from(format, &options.csv);
    run_source(
        source,
        Vec::new(),
        (input, output, input_bytes + scan, scan),
        (options, lines_from),
        on_existing,
        cancellation,
        progress,
    )
    .map_err(|error| match lines_from {
        Some(format) => read::csv::cell_at_file_line((input, format), &options.csv, error),
        None => error,
    })
}

pub(super) fn delimited(format: InputFormat) -> bool {
    matches!(
        format,
        InputFormat::Csv | InputFormat::Tsv | InputFormat::Psv | InputFormat::Txt
    )
}

pub(super) fn lines_from(format: InputFormat, csv: &CsvOptions) -> Option<InputFormat> {
    (delimited(format) && csv.fixed_widths.is_none()).then_some(format)
}

pub(super) fn open_table(
    (input, format, to): (&Path, InputFormat, OutputFormat),
    sheet: Option<&SheetSelector>,
    csv: &CsvOptions,
    force_string: &[String],
    discovered: &mut dyn FnMut(u64),
    cancellation: &ConversionCancellation,
) -> Result<read::BatchSource, IqlebError> {
    let codes = if delimited(format) && matches!(to, OutputFormat::Xlsx | OutputFormat::Ods) {
        read::csv::code_columns(input, format, csv)
    } else {
        Vec::new()
    };
    let mut csv = csv.clone();
    csv.column_types
        .extend(codes.iter().map(|name| (name.clone(), ColumnType::Text)));
    let mut source = read::open(
        input,
        format,
        sheet,
        &csv,
        force_string,
        read::SchemaScope::Complete(discovered),
        cancellation,
    )?;
    write::mark_numbers_as_text(&mut source, &codes);
    Ok(source)
}

pub(super) fn run_source(
    source: read::BatchSource,
    extra_notes: Vec<Note>,
    (input, output, total_bytes, scan): (&Path, &Path, u64, u64),
    (options, lines_from): (&ConvertOptions, Option<InputFormat>),
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
    progress: impl FnMut(Progress),
) -> Result<Written, IqlebError> {
    let (source, mut notes, tallies) = crate::nested::prepare_for(source, input, options.to);
    notes.extend(extra_notes);
    let (source, blank_header) =
        write::header::name_colliding_blanks(source, input, options.to, options.delimited.header);
    notes.extend(blank_header);
    let mut write_notes = Vec::new();
    let mut sheets = Vec::new();
    let split = match &options.split {
        Some(split) if options.to == OutputFormat::Xlsx => {
            Some(write::xlsx::Split::new(split, &source.schema, input)?)
        }
        _ => None,
    };
    let (source, expected) = match &split {
        _ if !options.verify_values => (source, None),
        Some(split) => {
            let (column, rows_per_sheet) = split.plan();
            let (source, digest) =
                crate::value_verify::split::tap(source, input, column, rows_per_sheet);
            (source, Some(Expected::Split(digest)))
        }
        None => {
            crate::value_verify::refuse_unsupported_target(options.to, output)?;
            let (source, digest) = crate::value_verify::tap(source, output)?;
            (source, Some(Expected::Values(digest)))
        }
    };

    if matches!(options.to, OutputFormat::Xlsx | OutputFormat::Ods) {
        if let (None, Some(total)) = (&split, source.total_rows) {
            write::xlsx::check_row_limit(total)?;
        }
    }
    if matches!(
        options.to,
        OutputFormat::Json
            | OutputFormat::Jsonl
            | OutputFormat::Msgpack
            | OutputFormat::Bson
            | OutputFormat::Cbor
    ) {
        write::json::check_columns(&source.schema)?;
    }

    let temp = TempOutput::reserve(output).map_err(|e| IqlebError::write_error(output, e))?;
    let dest = write::Destination {
        path: temp.path(),
        display: output,
    };

    let mut throttle = ProgressThrottle::new(
        progress,
        source.bytes_read.clone(),
        total_bytes,
        source.total_rows,
    )
    .after_scan(scan);
    pipelined(input, source, cancellation, |source| match options.to {
        OutputFormat::Parquet => write::parquet::write(
            source,
            dest,
            options.codec,
            options.row_group_size,
            options.parquet_jobs,
            &mut throttle,
        ),
        OutputFormat::Arrow => write::arrow_ipc::write(source, dest, &mut throttle),
        OutputFormat::Csv => write::csv::write(
            source,
            input,
            dest,
            b',',
            false,
            options.delimited.header,
            options.delimited.line_ending,
            &mut throttle,
        ),
        OutputFormat::Tsv => write::csv::write(
            source,
            input,
            dest,
            b'\t',
            false,
            options.delimited.header,
            options.delimited.line_ending,
            &mut throttle,
        ),
        OutputFormat::Psv => write::csv::write(
            source,
            input,
            dest,
            b'|',
            false,
            options.delimited.header,
            options.delimited.line_ending,
            &mut throttle,
        ),
        OutputFormat::DelimitedText => {
            let delim = options.delimited.delimiter.unwrap_or(b',');
            write::csv::write(
                source,
                input,
                dest,
                delim,
                true,
                options.delimited.header,
                options.delimited.line_ending,
                &mut throttle,
            )
        }
        OutputFormat::Json => write::json::write_array(source, input, dest, &mut throttle)
            .map(|found| write_notes.extend(found)),
        OutputFormat::Jsonl => write::json::write_lines(source, input, dest, &mut throttle)
            .map(|found| write_notes.extend(found)),
        OutputFormat::Msgpack | OutputFormat::Bson | OutputFormat::Cbor => {
            write::binary_json::write(options.to, source, input, dest, &mut throttle)
                .map(|found| write_notes.extend(found))
        }
        OutputFormat::Xlsx => {
            write::xlsx::write(source, input, dest, &mut throttle, cancellation, split).map(
                |(found, written)| {
                    write_notes = found;
                    sheets = written;
                },
            )
        }
        OutputFormat::Ods => {
            let line_of_row = |row| read::csv::line_of_row((input, lines_from?), &options.csv, row);
            let input = write::ods::Input {
                path: input,
                line_of_row: &line_of_row,
            };
            write::ods::write(source, input, dest, &mut throttle, cancellation)
                .map(|found| write_notes = found)
        }
        OutputFormat::Geojson | OutputFormat::Gpx | OutputFormat::Kml | OutputFormat::Kmz => {
            write::geodata::write(options.to, source, input, dest, &mut throttle)
                .map(|found| write_notes.extend(found))
        }
        OutputFormat::Docx
        | OutputFormat::Markdown
        | OutputFormat::PlainText
        | OutputFormat::Html
        | OutputFormat::Epub
        | OutputFormat::Pptx
        | OutputFormat::Odt
        | OutputFormat::Pdf => {
            unreachable!("document and PDF outputs are handled before the tabular path in convert")
        }
        OutputFormat::Png
        | OutputFormat::Jpeg
        | OutputFormat::Bmp
        | OutputFormat::Tiff
        | OutputFormat::Webp
        | OutputFormat::Gif
        | OutputFormat::Tga
        | OutputFormat::Pnm
        | OutputFormat::Qoi
        | OutputFormat::Ico
        | OutputFormat::Icns => {
            unreachable!("image outputs are handled by the image path in convert")
        }
        OutputFormat::Wav
        | OutputFormat::Aiff
        | OutputFormat::Flac
        | OutputFormat::M4a
        | OutputFormat::Caf
        | OutputFormat::Au => {
            unreachable!("audio outputs are handled by the audio path in convert")
        }
        OutputFormat::Srt
        | OutputFormat::Vtt
        | OutputFormat::Ass
        | OutputFormat::Ssa
        | OutputFormat::Ttml
        | OutputFormat::Sbv
        | OutputFormat::MicroDvd
        | OutputFormat::Lrc => {
            unreachable!("caption outputs are handled by the caption path in convert")
        }
        OutputFormat::Zip
        | OutputFormat::Tar
        | OutputFormat::TarGz
        | OutputFormat::TarZst
        | OutputFormat::TarXz
        | OutputFormat::TarBz2
        | OutputFormat::Gz
        | OutputFormat::Zst
        | OutputFormat::Xz
        | OutputFormat::Bz2
        | OutputFormat::Lz4
        | OutputFormat::SevenZ => {
            unreachable!("archive outputs are handled by the archive path in convert")
        }
        OutputFormat::Mp4
        | OutputFormat::Mov
        | OutputFormat::Mkv
        | OutputFormat::Webm
        | OutputFormat::ThreeGp
        | OutputFormat::ThreeG2
        | OutputFormat::M4v => {
            unreachable!("video outputs are handled by the video path in convert")
        }
        OutputFormat::Ttf | OutputFormat::Otf | OutputFormat::Woff | OutputFormat::Woff2 => {
            unreachable!("font outputs are handled by the font path in convert")
        }
        OutputFormat::Stl | OutputFormat::Obj | OutputFormat::Ply => {
            unreachable!("model outputs are handled by the model path in convert")
        }
    })?;
    let rows = throttle.finish();
    notes.extend(write_notes);
    notes.extend(tallies.notes());
    let notes = crate::note::settle(notes);
    if options.fail_on_loss {
        crate::note::refuse_loss(&notes, output)?;
    }
    match &expected {
        Some(Expected::Values(digest)) => crate::value_verify::verify_staged(
            digest,
            temp.path(),
            output,
            options.to,
            cancellation,
        )?,
        Some(Expected::Split(digest)) => {
            crate::value_verify::split::verify_staged(digest, temp.path(), output, cancellation)?;
        }
        None => {}
    }
    cancellation.checkpoint(output, cancel::COMMIT)?;
    temp.commit_with(output, on_existing)?;
    Ok(Written {
        rows,
        notes,
        sheets,
    })
}
