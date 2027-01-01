use std::path::Path;

use crate::cancel::{self, ConversionCancellation};
use crate::format::{allowed_outputs, InputEncoding, InputFormat, OutputFormat};
use crate::progress::Progress;
use crate::subtitle::{
    caption_notes, frame_rounding_note, parse_ass, parse_lrc, parse_microdvd, parse_sbv, parse_srt,
    parse_ttml, parse_vtt, plain_text_notes, read_captions, write_ass, write_lrc, write_microdvd,
    write_plain_text, write_sbv, write_srt, write_ttml, write_vtt, AssVariant, CaptionError,
    CaptionText, Captions,
};
use crate::{Detail, IqlebError};

use super::entry::plain_report;
use super::{
    check_output_compression, check_output_is_not_input, preflight_output_directory,
    ConvertOptions, ConvertReport, OnExisting, TempOutput,
};

pub(crate) fn expected(format: InputFormat) -> String {
    format!("{} captions", format.label())
}

pub(crate) fn caption_failure(
    input: &Path,
    format: InputFormat,
    error: CaptionError,
) -> IqlebError {
    IqlebError::InvalidData {
        path: input.display().to_string(),
        expected: Detail::name(expected(format)),
        detail: Detail::read_refused(error),
    }
}

pub(crate) fn read_caption_file(
    input: &Path,
    format: InputFormat,
    encoding: Option<InputEncoding>,
    frame_rate: Option<f64>,
) -> Result<(Captions, CaptionText), IqlebError> {
    let read = read_captions(input, &expected(format), encoding)?;
    let parsed = match format {
        InputFormat::Vtt => parse_vtt(&read.text),
        InputFormat::Ass | InputFormat::Ssa => parse_ass(&read.text),
        InputFormat::Ttml => parse_ttml(&read.text),
        InputFormat::Sbv => parse_sbv(&read.text),
        InputFormat::MicroDvd => parse_microdvd(&read.text, frame_rate),
        InputFormat::Lrc => parse_lrc(&read.text),
        _ => parse_srt(&read.text),
    };
    parsed
        .map(|captions| (captions, read))
        .map_err(|error| caption_failure(input, format, error))
}

pub(super) fn convert_caption_file(
    input: &Path,
    output: &Path,
    format: InputFormat,
    options: &ConvertOptions,
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
    mut progress: impl FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    if !allowed_outputs(format).contains(&options.to) {
        return Err(IqlebError::UnsupportedConversion {
            from: format,
            to: options.to,
        });
    }
    let rewrites_ass = matches!(
        (format, options.to),
        (InputFormat::Ass, OutputFormat::Ass) | (InputFormat::Ssa, OutputFormat::Ssa)
    );
    if rewrites_ass && options.csv.encoding.is_none() {
        return Err(IqlebError::UnsupportedConversion {
            from: format,
            to: options.to,
        });
    }
    check_output_compression(output, options.to)?;
    check_output_is_not_input(input, output, format)?;
    let input_bytes = std::fs::metadata(input)
        .map_err(|error| IqlebError::io(input, error))?
        .len();
    preflight_output_directory(output)?;
    let (captions, _) = read_caption_file(
        input,
        format,
        crate::read::csv::text_encoding(input, format, &options.csv),
        options.frame_rate,
    )?;
    let (notes, text) = match options.to {
        OutputFormat::PlainText => {
            let text = write_plain_text(&captions);
            (plain_text_notes(&captions, text.is_empty()), text)
        }
        to => {
            let target = match to {
                OutputFormat::Srt => "SRT",
                OutputFormat::Ass => "ASS",
                OutputFormat::Ssa => "SSA",
                OutputFormat::Ttml => "TTML",
                OutputFormat::Sbv => "SBV",
                OutputFormat::MicroDvd => "MicroDVD",
                OutputFormat::Lrc => "LRC",
                _ => "WebVTT",
            };
            let text = match to {
                OutputFormat::Srt => write_srt(&captions),
                OutputFormat::Ass => write_ass(&captions, AssVariant::Ass),
                OutputFormat::Ssa => write_ass(&captions, AssVariant::Ssa),
                OutputFormat::Ttml => write_ttml(&captions),
                OutputFormat::Sbv => write_sbv(&captions),
                OutputFormat::MicroDvd => write_microdvd(&captions, options.frame_rate),
                OutputFormat::Lrc => write_lrc(&captions),
                _ => write_vtt(&captions),
            }
            .map_err(|error| IqlebError::write_output_refused(output, &error.to_string()))?;
            let mut notes = caption_notes(&captions, target);
            let frame_rate = options.frame_rate.filter(|_| to == OutputFormat::MicroDvd);
            notes.extend(frame_rate.and_then(|rate| frame_rounding_note(&captions, rate)));
            (notes, text)
        }
    };
    if options.fail_on_loss {
        crate::note::refuse_loss(&notes, output)?;
    }
    progress(Progress {
        rows: 0,
        bytes_read: Some(input_bytes),
        total_bytes: input_bytes,
        total_rows: None,
    });
    let temp =
        TempOutput::reserve(output).map_err(|error| IqlebError::write_error(output, error))?;
    std::fs::write(temp.path(), &text).map_err(|error| IqlebError::write_foreign(output, error))?;
    cancellation.checkpoint(output, cancel::COMMIT)?;
    temp.commit_with(output, on_existing)?;
    Ok(ConvertReport {
        rows: captions.cues.len() as u64,
        ..plain_report(input_bytes, text.len() as u64, notes)
    })
}
