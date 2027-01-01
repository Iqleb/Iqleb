use std::path::Path;

use super::archive::convert_archive_file;
use super::audio::convert_audio_file;
use super::deck_image::convert_deck_image;
use super::document_errors::document_progress;
use super::documents::{
    read_document, run_document_to_docx, run_document_to_epub, run_document_to_html,
    run_document_to_markdown, run_document_to_odt, run_document_to_plain_text, run_pdf_to_docx,
    run_pdf_to_plain_text,
};
use super::font::convert_font_file;
use super::image::convert_image;
use super::model::convert_model_file;
use super::pdf_epub::run_pdf_to_epub;
use super::pdf_html::run_pdf_to_html;
use super::pdf_markdown::run_pdf_to_markdown;
use super::pdf_pptx::run_pdf_to_pptx;
use super::pdf_tables::{run_pdf_to_table, run_pdf_to_xlsx};
use super::presentation::convert_presentation_to_pdf;
use super::presentation_pptx::run_presentation_to_pptx;
use super::run::{run_once, Written};
use super::scan::retrying_late_columns;
use super::subtitle::convert_caption_file;
use super::table_markdown::convert_table_to_markdown;
use super::table_pdf::convert_table_to_pdf;
use super::video::convert_video_file;
use super::video_audio::convert_video_to_audio;
use super::{
    check_output_compression, check_output_is_not_input, output_len,
    output_path_has_trailing_separator, preflight_output_directory, validate_output_path,
    ConvertOptions, ConvertReport, OnExisting, ResourceArbiter, MAX_ROW_GROUP_SIZE,
    MIN_ROW_GROUP_SIZE,
};
use crate::cancel::{self, ConversionCancellation};
use crate::format::{
    allowed_outputs, Codec, InputFormat, OutputFormat, MAX_ZSTD_LEVEL, MIN_ZSTD_LEVEL,
};
use crate::note::split_notes;
use crate::progress::Progress;
use crate::{read, IqlebError};

pub(super) fn convert_guarded(
    input: &Path,
    output: &Path,
    options: &ConvertOptions,
    on_existing: OnExisting,
    resources: &ResourceArbiter,
    cancellation: &ConversionCancellation,
    progress: &mut dyn FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    if output_path_has_trailing_separator(output) {
        validate_output_path(output)?;
    }
    let _permit = resources.acquire(input, options.to, cancellation)?;
    let mut progress = resources.progress(progress);
    cancellation.checkpoint(input, cancel::DISCOVERY)?;
    let declared = InputFormat::from_path(input)?;
    crate::read::refuse_empty_file(input)?;
    check_output_delimiter(options)?;
    let format = crate::sniff::refine_format_for(input, declared, &options.csv, Some(options.to))?;
    if options.image.max_bytes().is_some() && format.family() != crate::format::Family::Image {
        return Err(crate::image::max_bytes_needs_image(output));
    }
    if options.image.svg_size().is_some() && format != InputFormat::Svg {
        return Err(crate::image::svg_size_needs_svg(input));
    }
    if options.slide_dpi.is_some()
        && (format.family() != crate::format::Family::Presentation
            || matches!(options.to, OutputFormat::Pdf | OutputFormat::Pptx))
    {
        return Err(crate::deck_image::slide_dpi_needs_deck_image(input));
    }
    if format.family() == crate::format::Family::Document
        && !(format == InputFormat::Pdf && crate::fanout::pdf_selects_tables(options.to))
    {
        if !allowed_outputs(format).contains(&options.to) {
            return Err(IqlebError::UnsupportedConversion {
                from: format,
                to: options.to,
            });
        }
        let read = |path: &Path| read_document(path, format, options, cancellation);
        return match (format, options.to) {
            (InputFormat::Pdf, OutputFormat::Docx) => {
                let total_bytes = std::fs::metadata(input)
                    .map_err(|error| IqlebError::io(input, error))?
                    .len();
                run_pdf_to_docx(
                    input,
                    output,
                    on_existing,
                    options.fail_on_loss,
                    options.verify_structure,
                    options.image.strip_metadata(),
                    cancellation,
                    |snapshot| {
                        progress(document_progress(snapshot, total_bytes));
                    },
                )
            }
            (InputFormat::Pdf, OutputFormat::Markdown) => {
                let total_bytes = std::fs::metadata(input)
                    .map_err(|error| IqlebError::io(input, error))?
                    .len();
                run_pdf_to_markdown(
                    input,
                    output,
                    on_existing,
                    options.fail_on_loss,
                    options.verify_structure,
                    cancellation,
                    |snapshot| {
                        progress(document_progress(snapshot, total_bytes));
                    },
                )
            }
            (InputFormat::Pdf, OutputFormat::Html) => {
                let total_bytes = std::fs::metadata(input)
                    .map_err(|error| IqlebError::io(input, error))?
                    .len();
                run_pdf_to_html(
                    input,
                    output,
                    on_existing,
                    options,
                    cancellation,
                    |snapshot| {
                        progress(document_progress(snapshot, total_bytes));
                    },
                )
            }
            (InputFormat::Pdf, OutputFormat::Epub) => {
                let total_bytes = std::fs::metadata(input)
                    .map_err(|error| IqlebError::io(input, error))?
                    .len();
                run_pdf_to_epub(
                    input,
                    output,
                    on_existing,
                    options,
                    cancellation,
                    |snapshot| {
                        progress(document_progress(snapshot, total_bytes));
                    },
                )
            }
            (InputFormat::Pdf, OutputFormat::Pptx) => {
                let total_bytes = std::fs::metadata(input)
                    .map_err(|error| IqlebError::io(input, error))?
                    .len();
                run_pdf_to_pptx(
                    input,
                    output,
                    on_existing,
                    options.fail_on_loss,
                    options.image.strip_metadata(),
                    cancellation,
                    |snapshot| {
                        progress(document_progress(snapshot, total_bytes));
                    },
                )
            }
            (InputFormat::Pdf, OutputFormat::Xlsx) => {
                run_pdf_to_xlsx(input, output, on_existing, cancellation, &mut progress)
            }
            (InputFormat::Pdf, OutputFormat::PlainText) => {
                let total_bytes = std::fs::metadata(input)
                    .map_err(|error| IqlebError::io(input, error))?
                    .len();
                run_pdf_to_plain_text(input, output, on_existing, cancellation, |snapshot| {
                    progress(document_progress(snapshot, total_bytes));
                })
            }
            (InputFormat::Asciidoc | InputFormat::Rst, _) => super::markup::run_markup(
                input,
                output,
                on_existing,
                &mut progress,
                format,
                options,
                cancellation,
            ),
            (InputFormat::Eml | InputFormat::Mbox, _) => super::mail::run_mail(
                input,
                output,
                on_existing,
                &mut progress,
                format,
                options,
                cancellation,
            ),
            (_, OutputFormat::Docx) => run_document_to_docx(
                input,
                output,
                on_existing,
                cancellation,
                options.fail_on_loss,
                options.verify_structure,
                options.image.strip_metadata(),
                &mut progress,
                read,
            ),
            (_, OutputFormat::Markdown) => run_document_to_markdown(
                input,
                output,
                on_existing,
                cancellation,
                options.fail_on_loss,
                options.verify_structure,
                &mut progress,
                format == InputFormat::PlainText,
                read,
            ),
            (_, OutputFormat::PlainText) => run_document_to_plain_text(
                input,
                output,
                on_existing,
                cancellation,
                &mut progress,
                read,
            ),
            (_, OutputFormat::Html) => run_document_to_html(
                input,
                output,
                on_existing,
                cancellation,
                options,
                &mut progress,
                read,
            ),
            (_, OutputFormat::Epub) => run_document_to_epub(
                input,
                output,
                on_existing,
                cancellation,
                options,
                &mut progress,
                read,
            ),
            (_, OutputFormat::Odt) => run_document_to_odt(
                input,
                output,
                on_existing,
                cancellation,
                options.image.strip_metadata(),
                &mut progress,
                read,
            ),
            _ => Err(IqlebError::UnsupportedConversion {
                from: format,
                to: options.to,
            }),
        };
    }
    if format.family() == crate::format::Family::Font {
        return convert_font_file(
            input,
            output,
            format,
            options,
            on_existing,
            cancellation,
            &mut progress,
        );
    }
    if format.family() == crate::format::Family::Model {
        return convert_model_file(
            input,
            output,
            format,
            options,
            on_existing,
            cancellation,
            &mut progress,
        );
    }
    if format == InputFormat::Odp && options.to == OutputFormat::Pptx {
        return run_presentation_to_pptx(
            input,
            output,
            format,
            options,
            on_existing,
            cancellation,
            &mut progress,
        );
    }
    if format.family() == crate::format::Family::Presentation
        && !matches!(options.to, OutputFormat::Pdf | OutputFormat::Pptx)
    {
        return convert_deck_image(
            input,
            output,
            format,
            options,
            on_existing,
            cancellation,
            &mut progress,
        );
    }
    if format.family() == crate::format::Family::Presentation {
        return convert_presentation_to_pdf(
            input,
            output,
            format,
            options,
            on_existing,
            cancellation,
            &mut progress,
        );
    }
    if matches!(format, InputFormat::Cbz | InputFormat::Cb7) {
        return super::comic::convert_comic_file(
            input,
            output,
            format,
            options,
            on_existing,
            cancellation,
            progress,
        );
    }
    if format.family() == crate::format::Family::Archive {
        return convert_archive_file(
            input,
            output,
            format,
            options,
            on_existing,
            cancellation,
            &mut progress,
        );
    }
    if format.family() == crate::format::Family::Audio {
        return convert_audio_file(
            input,
            output,
            format,
            options,
            on_existing,
            cancellation,
            &mut progress,
        );
    }
    if format.family() == crate::format::Family::Video {
        if options.to.family() == crate::format::Family::Audio {
            return convert_video_to_audio(
                input,
                output,
                format,
                options,
                on_existing,
                cancellation,
                &mut progress,
            );
        }
        return convert_video_file(
            input,
            output,
            format,
            options,
            on_existing,
            cancellation,
            &mut progress,
        );
    }
    if format.family() == crate::format::Family::Subtitle {
        return convert_caption_file(
            input,
            output,
            format,
            options,
            on_existing,
            cancellation,
            &mut progress,
        );
    }
    if format.family() == crate::format::Family::Image && options.to == OutputFormat::Pdf {
        return crate::image_pdf::write_pdf(
            &[input],
            output,
            options,
            on_existing,
            cancellation,
            &mut progress,
        );
    }
    if format.family() == crate::format::Family::Image {
        return convert_image(
            input,
            output,
            format,
            options,
            on_existing,
            cancellation,
            &mut progress,
        );
    }
    let offered = crate::sniff::offered_format(declared, format);
    if !allowed_outputs(offered).contains(&options.to) {
        return Err(IqlebError::UnsupportedConversion {
            from: offered,
            to: options.to,
        });
    }
    check_output_compression(output, options.to)?;
    if options.to == OutputFormat::Parquet {
        if !(MIN_ROW_GROUP_SIZE..=MAX_ROW_GROUP_SIZE).contains(&options.row_group_size) {
            return Err(IqlebError::InvalidRowGroupSize {
                given: options.row_group_size,
            });
        }
        if let Codec::Zstd { level } = options.codec {
            if !(MIN_ZSTD_LEVEL..=MAX_ZSTD_LEVEL).contains(&level) {
                return Err(IqlebError::InvalidZstdLevel {
                    given: level.to_string(),
                });
            }
        }
    }
    check_output_is_not_input(input, output, format)?;
    let input_bytes = std::fs::metadata(input)
        .map_err(|e| IqlebError::io(input, e))?
        .len();

    preflight_output_directory(output)?;
    if options.to == OutputFormat::Markdown {
        return convert_table_to_markdown(
            input,
            output,
            format,
            options,
            on_existing,
            input_bytes,
            cancellation,
            &mut progress,
        );
    }
    if options.to == OutputFormat::Pdf {
        return convert_table_to_pdf(
            input,
            output,
            format,
            options,
            on_existing,
            input_bytes,
            cancellation,
            &mut progress,
        );
    }
    let Written {
        rows,
        notes,
        sheets,
    } = if format == InputFormat::Pdf {
        run_pdf_to_table(
            input,
            output,
            options,
            on_existing,
            cancellation,
            &mut progress,
        )?
    } else {
        convert_recovering(
            input,
            output,
            options,
            on_existing,
            format,
            input_bytes,
            cancellation,
            &mut progress,
        )?
    };

    let output_bytes = output_len(output)?;
    let (notes, note_details) = split_notes(notes);

    Ok(ConvertReport {
        sheets,
        verification: options.verify_values.then_some("values"),
        image: None,
        rows,
        input_bytes,
        output_bytes,
        notes,
        note_details,
        document: None,
    })
}

pub(super) fn check_output_delimiter(options: &ConvertOptions) -> Result<(), IqlebError> {
    match options.delimited.delimiter {
        Some(_) if options.to != OutputFormat::DelimitedText => {
            Err(IqlebError::UnsupportedOutputDelimiter { to: options.to })
        }
        Some(delimiter) => crate::format::validate_output_delimiter(delimiter),
        None => Ok(()),
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn convert_recovering(
    input: &Path,
    output: &Path,
    options: &ConvertOptions,
    on_existing: OnExisting,
    format: InputFormat,
    input_bytes: u64,
    cancellation: &ConversionCancellation,
    mut progress: impl FnMut(Progress),
) -> Result<Written, IqlebError> {
    let (mut written, late) =
        retrying_late_columns(input, format, &options.csv, cancellation, |forced| {
            run_once(
                input,
                output,
                options,
                on_existing,
                format,
                forced,
                input_bytes,
                cancellation,
                &mut progress,
            )
        })?;

    if !late.forced.is_empty() {
        written.notes.extend(read::csv::fallback_notes(
            (input, format),
            &options.csv,
            &late,
        ));
    }
    Ok(written)
}
