use std::io::{BufWriter, Write};
use std::path::Path;

use super::document_errors::{
    map_html_write_error, map_markdown_write_error, map_pdf_to_docx_error,
    map_plain_text_write_error,
};
use super::documents::{document_input_bytes, document_title, read_document};
use super::guarded::check_output_delimiter;
use super::run::delimited;
use super::scan::scan_bytes;
use super::{
    pipelined, process_resources, ConvertOptions, ConvertReport, DocumentConversionFidelity,
    DocumentConversionReport,
};
use crate::cancel::ConversionCancellation;
use crate::format::{allowed_outputs, InputFormat, OutputFormat};
use crate::note::{split_notes, Note};
use crate::progress::{DiscoveryProgress, Progress, ProgressThrottle};
use crate::rich_content::{
    read_pdf_for_plain_text, remove_photo_details, write_html, write_markdown, write_plain_text,
    write_plain_text_markdown, Document,
};
use crate::{read, write, IqlebError};

pub(super) fn stream_once(
    input: &Path,
    options: &ConvertOptions,
    mut writer: &mut dyn Write,
    cancellation: &ConversionCancellation,
    progress: &mut dyn FnMut(Progress),
    force_string: &[String],
    fallback_notes: Vec<Note>,
) -> Result<ConvertReport, IqlebError> {
    let _permit = process_resources().acquire(input, options.to, cancellation)?;
    let mut progress = process_resources().progress(progress);
    let declared = InputFormat::from_path(input)?;
    crate::read::refuse_empty_file(input)?;
    check_output_delimiter(options)?;
    let format = crate::sniff::refine_format_for(input, declared, &options.csv, Some(options.to))?;
    let offered = crate::sniff::offered_format(declared, format);
    if !allowed_outputs(offered).contains(&options.to) {
        return Err(IqlebError::UnsupportedConversion {
            from: offered,
            to: options.to,
        });
    }
    if matches!(format, InputFormat::Asciidoc | InputFormat::Rst) {
        return super::markup::stream_markup(
            input,
            &mut writer,
            format,
            options,
            cancellation,
            &mut progress,
        );
    }
    if matches!(format, InputFormat::Eml | InputFormat::Mbox) {
        return super::mail::stream_mail(
            input,
            &mut writer,
            format,
            options,
            cancellation,
            &mut progress,
        );
    }
    if options.to == OutputFormat::Markdown && format.family() == crate::format::Family::Tabular {
        return super::table_markdown::stream_table(
            input,
            &mut writer,
            format,
            options,
            cancellation,
            &mut progress,
        );
    }
    let streams_document = match options.to {
        OutputFormat::PlainText => matches!(
            format,
            InputFormat::Markdown
                | InputFormat::Docx
                | InputFormat::Pdf
                | InputFormat::Epub
                | InputFormat::Fb2
                | InputFormat::Odt
                | InputFormat::Ipynb
                | InputFormat::Rtf
                | InputFormat::Rtfd
                | InputFormat::TextClipping
                | InputFormat::Html
        ),
        OutputFormat::Markdown => matches!(
            format,
            InputFormat::Docx
                | InputFormat::PlainText
                | InputFormat::Rtf
                | InputFormat::Rtfd
                | InputFormat::TextClipping
                | InputFormat::Epub
                | InputFormat::Fb2
                | InputFormat::Odt
                | InputFormat::Ipynb
                | InputFormat::Html
        ),
        OutputFormat::Html => matches!(
            format,
            InputFormat::Docx
                | InputFormat::Markdown
                | InputFormat::PlainText
                | InputFormat::Epub
                | InputFormat::Ipynb
        ),
        _ => false,
    };
    if streams_document {
        let input_bytes = document_input_bytes(input)?;
        let mut document = if format == InputFormat::Pdf {
            read_pdf_for_plain_text(input, cancellation, |_| {})
                .map_err(|error| map_pdf_to_docx_error(input, Path::new("standard output"), error))?
                .document
        } else {
            read_document(input, format, options, cancellation)?
        };
        if options.to == OutputFormat::Html && options.image.strip_metadata() {
            remove_photo_details(&mut document.media);
        }
        return stream_document(
            input,
            &document,
            input_bytes,
            &mut writer,
            format,
            options,
            cancellation,
            &mut progress,
        );
    }
    if !matches!(
        options.to,
        OutputFormat::Csv
            | OutputFormat::Tsv
            | OutputFormat::Psv
            | OutputFormat::DelimitedText
            | OutputFormat::Json
            | OutputFormat::Jsonl
            | OutputFormat::PlainText
    ) {
        return Err(IqlebError::UnsupportedStreamingOutput { to: options.to });
    }

    let input_bytes = std::fs::metadata(input)
        .map_err(|e| IqlebError::io(input, e))?
        .len();
    let scan = scan_bytes(format, input_bytes);
    let mut discovery = DiscoveryProgress::new(&mut progress, input_bytes + scan);
    if delimited(format) {
        if let Some(columns) = read::csv::declared_header_columns(input, format, &options.csv) {
            write::check_target_columns(options.to, columns, Path::new("standard output"))?;
        }
    }
    let source = read::open(
        input,
        format,
        options.sheet.as_ref(),
        &options.csv,
        force_string,
        read::SchemaScope::Complete(&mut |bytes| discovery.report(bytes)),
        cancellation,
    )?;
    let (source, mut notes, tallies) = crate::nested::prepare_for(source, input, options.to);
    let (source, blank_header) =
        write::header::name_colliding_blanks(source, input, options.to, options.delimited.header);
    notes.extend(blank_header);
    if matches!(options.to, OutputFormat::Json | OutputFormat::Jsonl) {
        write::json::check_columns(&source.schema)?;
    }

    let display = Path::new("standard output");
    let mut out = BufWriter::new(writer);
    let mut throttle = ProgressThrottle::new(
        progress,
        source.bytes_read.clone(),
        input_bytes + scan,
        source.total_rows,
    )
    .after_scan(scan);
    pipelined(input, source, cancellation, |source| match options.to {
        OutputFormat::Csv => write::csv::write_to(
            source,
            &mut out,
            input,
            display,
            b',',
            false,
            options.delimited.header,
            options.delimited.line_ending,
            &mut throttle,
        ),
        OutputFormat::Tsv => write::csv::write_to(
            source,
            &mut out,
            input,
            display,
            b'\t',
            false,
            options.delimited.header,
            options.delimited.line_ending,
            &mut throttle,
        ),
        OutputFormat::Psv => write::csv::write_to(
            source,
            &mut out,
            input,
            display,
            b'|',
            false,
            options.delimited.header,
            options.delimited.line_ending,
            &mut throttle,
        ),
        OutputFormat::DelimitedText => {
            let delim = options.delimited.delimiter.unwrap_or(b',');
            write::csv::write_to(
                source,
                &mut out,
                input,
                display,
                delim,
                true,
                options.delimited.header,
                options.delimited.line_ending,
                &mut throttle,
            )
        }
        OutputFormat::Json => {
            write::json::write_array_to(source, &mut out, input, display, &mut throttle)
                .map(|found| notes.extend(found))
        }
        OutputFormat::Jsonl => {
            write::json::write_lines_to(source, &mut out, input, display, &mut throttle)
                .map(|found| notes.extend(found))
        }
        OutputFormat::Parquet
        | OutputFormat::Arrow
        | OutputFormat::Msgpack
        | OutputFormat::Bson
        | OutputFormat::Cbor
        | OutputFormat::Xlsx
        | OutputFormat::Ods
        | OutputFormat::Geojson
        | OutputFormat::Gpx
        | OutputFormat::Kml
        | OutputFormat::Kmz
        | OutputFormat::Docx
        | OutputFormat::Markdown
        | OutputFormat::PlainText
        | OutputFormat::Html
        | OutputFormat::Epub
        | OutputFormat::Pptx
        | OutputFormat::Odt
        | OutputFormat::Png
        | OutputFormat::Jpeg
        | OutputFormat::Bmp
        | OutputFormat::Tiff
        | OutputFormat::Webp
        | OutputFormat::Gif
        | OutputFormat::Tga
        | OutputFormat::Pnm
        | OutputFormat::Qoi
        | OutputFormat::Ico
        | OutputFormat::Icns
        | OutputFormat::Wav
        | OutputFormat::Aiff
        | OutputFormat::Flac
        | OutputFormat::M4a
        | OutputFormat::Caf
        | OutputFormat::Au
        | OutputFormat::Srt
        | OutputFormat::Vtt
        | OutputFormat::Ass
        | OutputFormat::Ssa
        | OutputFormat::Ttml
        | OutputFormat::Sbv
        | OutputFormat::MicroDvd
        | OutputFormat::Lrc
        | OutputFormat::Zip
        | OutputFormat::Tar
        | OutputFormat::TarGz
        | OutputFormat::Gz
        | OutputFormat::TarZst
        | OutputFormat::TarXz
        | OutputFormat::TarBz2
        | OutputFormat::Zst
        | OutputFormat::Xz
        | OutputFormat::Bz2
        | OutputFormat::Lz4
        | OutputFormat::SevenZ
        | OutputFormat::Mp4
        | OutputFormat::Mov
        | OutputFormat::Mkv
        | OutputFormat::Webm
        | OutputFormat::ThreeGp
        | OutputFormat::ThreeG2
        | OutputFormat::M4v
        | OutputFormat::Ttf
        | OutputFormat::Otf
        | OutputFormat::Woff
        | OutputFormat::Woff2
        | OutputFormat::Stl
        | OutputFormat::Obj
        | OutputFormat::Ply
        | OutputFormat::Pdf => Err(IqlebError::UnsupportedStreamingOutput { to: options.to }),
    })?;
    out.flush()
        .map_err(|e| IqlebError::write_foreign(display, e))?;
    let rows = throttle.finish();
    notes.extend(tallies.notes());
    notes.extend(fallback_notes);
    let (notes, note_details) = split_notes(crate::note::settle(notes));

    Ok(ConvertReport {
        sheets: Vec::new(),
        verification: None,
        image: None,
        rows,
        input_bytes,
        output_bytes: 0,
        notes,
        note_details,
        document: None,
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn stream_document(
    input: &Path,
    document: &Document,
    input_bytes: u64,
    writer: &mut impl Write,
    format: InputFormat,
    options: &ConvertOptions,
    cancellation: &ConversionCancellation,
    mut progress: impl FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    let display = Path::new("standard output");
    progress(Progress {
        rows: 0,
        bytes_read: Some(input_bytes),
        total_bytes: input_bytes,
        total_rows: None,
    });
    let (text, diagnostics, fidelity) = match options.to {
        OutputFormat::PlainText => {
            let written = write_plain_text(document)
                .map_err(|error| map_plain_text_write_error(display, error))?;
            (
                written.text,
                written.diagnostics,
                DocumentConversionFidelity::PlainTextFlattened,
            )
        }
        OutputFormat::Markdown => {
            let written = if format == InputFormat::PlainText {
                write_plain_text_markdown(document)
            } else {
                write_markdown(document)
            }
            .map_err(|error| map_markdown_write_error(display, error))?;
            (
                written.markdown,
                written.diagnostics,
                DocumentConversionFidelity::MarkdownSemanticEditable,
            )
        }
        OutputFormat::Html => {
            let written = write_html(document, &document_title(input, options))
                .map_err(|error| map_html_write_error(display, error))?;
            (
                written.html,
                written.diagnostics,
                DocumentConversionFidelity::HtmlSemanticReadable,
            )
        }
        _ => return Err(IqlebError::UnsupportedStreamingOutput { to: options.to }),
    };
    cancellation.checkpoint(display, crate::cancel::ENCODE)?;
    writer
        .write_all(text.as_bytes())
        .and_then(|()| writer.flush())
        .map_err(|error| IqlebError::write_foreign(display, error))?;
    Ok(ConvertReport {
        sheets: Vec::new(),
        verification: None,
        image: None,
        rows: 0,
        input_bytes,
        output_bytes: 0,
        notes: Vec::new(),
        note_details: Vec::new(),
        document: Some(DocumentConversionReport {
            pages: None,
            fallback_pages: 0,
            fidelity,
            diagnostics,
        }),
    })
}
