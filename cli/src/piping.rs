use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError};
use std::time::Duration;

use iqleb_cli::{OutputCompression, TargetFormat};
use iqleb_core::{
    allowed_outputs, convert_on_existing, ClaimedFile, Codec, ConvertOptions, ConvertReport,
    CsvOptions, DelimitedOutputOptions, Family, ImageOptions, InputFormat, IqlebError,
    OutputFormat, SheetSelector,
};

use crate::convert::CANCELLATION;
use crate::existing::{is_file, refusal, replaced_suffix, IfExists};
use crate::output::{
    conversion_suffix, diagnostic, display_path, display_text, human_bytes, out,
    print_report_advisories, verified_suffix,
};
use crate::single::{
    check_verifiable, conversion_failure, conversion_target, delimiter_warning,
    detected_delimiter_note, detected_encoding_note, explicit_target, extension_delimiter,
    non_tabular_warning,
};

#[allow(clippy::too_many_arguments)]
pub(crate) fn convert_piped(
    inputs: Vec<PathBuf>,
    from_ext: Option<String>,
    output: Option<PathBuf>,
    output_compression: Option<OutputCompression>,
    stdout_output: bool,
    to: Option<TargetFormat>,
    codec: Codec,
    row_group_size: usize,
    jobs: Option<usize>,
    sheet: Option<SheetSelector>,
    resolve_after_staging: Option<String>,
    verify: bool,
    csv: CsvOptions,
    delimited: DelimitedOutputOptions,
    image: ImageOptions,
    pdf: iqleb_core::PdfPageOptions,
    if_exists: IfExists,
) -> Result<(), String> {
    let stdin_input = inputs.len() == 1 && inputs[0].as_os_str() == "-";
    let csv = CsvOptions {
        detect_delimiter: !stdin_input,
        detect_encoding: !stdin_input,
        ..csv
    };
    if !stdin_input && inputs.len() != 1 {
        return Err("writing to stdout needs a single input.".to_string());
    }

    let probe: PathBuf = match (stdin_input, from_ext.as_deref()) {
        (true, Some(extension)) => PathBuf::from(format!("standard-input.{extension}")),
        (true, None) => unreachable!("stdin requires --from (validated by the caller)"),
        (false, _) => inputs[0].clone(),
    };
    let input_label = if stdin_input {
        "standard input".to_string()
    } else {
        inputs[0].display().to_string()
    };

    if !stdin_input {
        crate::inputs::check_regular_input(&probe)?;
    }
    let format = InputFormat::from_path(&probe).map_err(|error| error.to_string())?;
    let format = if !stdin_input {
        crate::refine::refined_format(&probe, format, &csv, explicit_target(to, output.as_deref()))
            .map_err(|error| crate::single::conversion_failure(&error))?
    } else {
        format
    };
    let (format, mut pre_staged) = if stdin_input {
        read_error_of_stdin(
            format,
            from_ext.as_deref(),
            &csv,
            explicit_target(to, output.as_deref()),
        )?
    } else {
        (format, None)
    };
    let to = conversion_target(format, to, output.as_deref())?;
    let remux = format.family() == Family::Video && to.family() == Family::Video;
    if !remux && !allowed_outputs(format).contains(&to) {
        return Err(IqlebError::UnsupportedConversion { from: format, to }.to_string());
    }
    crate::inputs::reject_max_size_off_jpeg_image(format, to, image.max_bytes().is_some())?;
    iqleb_cli::column_types::refuse_unless_delimited(&probe, format, &csv)
        .map_err(|message| relabel_staged(&message, stdin_input.then_some(probe.as_path())))?;
    crate::inputs::reject_fail_on_loss_document(&input_label, format, to)?;
    crate::inputs::reject_stream_selection_off_video(format)?;
    crate::inputs::check_svg_size(&probe, format, image)
        .and_then(|()| crate::inputs::check_slide_dpi(&probe, format, to))
        .map_err(|error| {
            relabel_staged(
                &conversion_failure(&error),
                stdin_input.then_some(probe.as_path()),
            )
        })?;
    if verify {
        check_verifiable(&input_label, format, to)?;
    }
    if sheet.is_some() {
        crate::fanout::check_selector(&probe, (format, Some(to)), crate::fanout::SELECTOR_FLAGS)
            .map_err(|message| relabel_staged(&message, stdin_input.then_some(probe.as_path())))?;
    }
    let output = if stdout_output {
        if verify {
            return Err(
                "--verify can't be used when writing to stdout — there's no file to re-read."
                    .to_string(),
            );
        }
        if !streams_to_stdout(format, to) {
            return Err(IqlebError::UnsupportedStreamingOutput { to }.to_string());
        }
        if format == InputFormat::Pdf && iqleb_core::pdf_selects_tables(to) {
            return Err(format!(
                "PDF tables can't be written to standard output. Write them to a file with -o, such as -o tables.{}.",
                to.extension()
            ));
        }
        crate::output::ensure_stdout_writable()?;
        None
    } else {
        let output = output
            .ok_or_else(|| "reading from stdin needs -o to name the output file.".to_string())?;
        let output = crate::inputs::apply_output_compression(output, to, output_compression)?;
        crate::inputs::check_output_is_not_schema_file(&output)
            .map_err(|error| error.to_string())?;
        if if_exists == IfExists::Skip && iqleb_core::output_path_exists(&output) {
            out(format_args!(
                "{} → {} (skipped: already exists)",
                display_text(&input_label),
                display_path(&output)
            ));
            return Ok(());
        }
        if if_exists == IfExists::Refuse && is_file(&output) {
            return Err(refusal(&output));
        }
        Some(output)
    };

    let _staged;
    let _sidecars;
    let input_path: PathBuf = if stdin_input {
        let staged = match pre_staged.take() {
            Some(staged) => staged,
            None => stage_stdin(from_ext.as_deref().unwrap_or_default())?,
        };
        let path = staged.path().to_path_buf();
        _sidecars = Some(StagedSidecars(path.clone()));
        _staged = Some(staged);
        path
    } else {
        _sidecars = None;
        _staged = None;
        inputs[0].clone()
    };

    let staged_path = stdin_input.then_some(input_path.as_path());
    let sheet = match resolve_after_staging {
        Some(typed) => {
            match crate::inputs::parse_selector(&typed, std::slice::from_ref(&input_path)) {
                SheetSelector::All => {
                    let names: Vec<String> = iqleb_core::sheets(&input_path)
                        .map(|sheets| sheets.into_iter().map(|sheet| sheet.name).collect())
                        .unwrap_or_default();
                    return Err(fan_out_refusal(&typed, &names));
                }
                selector => Some(selector),
            }
        }
        None => sheet,
    };

    if let Some(note) = detected_encoding_note(&input_label, &input_path, format, &csv) {
        diagnostic(format_args!("{}", display_text(&note)));
    }
    if format != InputFormat::PlainText {
        if iqleb_core::txt_looks_non_tabular(&input_path, &csv).unwrap_or(false) {
            diagnostic(format_args!(
                "{}",
                display_text(&non_tabular_warning(&input_label))
            ));
        }
        if let Ok(Some(delimiter)) = iqleb_core::suggested_delimiter(&input_path, &csv) {
            let line = if stdin_input {
                delimiter_warning(&input_label, &delimiter)
            } else {
                detected_delimiter_note(&input_label, &delimiter, extension_delimiter(&input_path))
            };
            diagnostic(format_args!("{}", display_text(&line)));
        }
    }
    if let Some(error) =
        iqleb_core::audio_self_conversion(&input_path, format, to, &crate::convert::audio_options())
    {
        return Err(error.to_string());
    }
    crate::maturity::announce_beta(format, to);
    let options = ConvertOptions {
        to,
        codec,
        row_group_size,
        parquet_jobs: jobs,
        sheet,
        csv,
        delimited,
        image: image.with_verify(verify),
        audio: crate::convert::audio_options(),
        video: crate::convert::video_selection(),
        frame_rate: crate::convert::frame_rate(),
        split: crate::convert::split(),
        archive_level: crate::convert::archive_level(),
        pdf,
        fail_on_loss: crate::convert::fail_on_loss(),
        slide_dpi: crate::convert::slide_dpi(),
        verify_values: crate::verify_level::values(),
        verify_structure: iqleb_core::structural_output(format, to) && verify,
        input_stands_alone: stdin_input,
    };

    let Some(output) = output else {
        let stdout = std::io::stdout();
        let Some(mut report) = stream_to_writer(
            stdout.lock(),
            &input_path,
            &options,
            format,
            &input_label,
            staged_path,
        )?
        else {
            return Ok(());
        };
        relabel_report_notes(&mut report, staged_path);
        print_report_advisories(&report, None);
        diagnostic(format_args!(
            "{} → stdout{}",
            display_text(&input_label),
            conversion_suffix(&report, format)
        ));
        return Ok(());
    };

    let (converted, replaced) = iqleb_core::watch_replaced(&output, || {
        convert_on_existing(
            &input_path,
            &output,
            &options,
            if_exists.on_existing(),
            &CANCELLATION,
            |_| {},
        )
    });
    let mut report = match converted {
        Ok(report) => report,
        Err(error) if if_exists == IfExists::Skip && error.is_destination_occupied() => {
            out(format_args!(
                "{} → {} (skipped: already exists)",
                display_text(&input_label),
                display_path(&output)
            ));
            return Ok(());
        }
        Err(error) => {
            if let Some(existing) = if_exists.refused_path(&error) {
                return Err(refusal(existing));
            }
            crate::convert::record_loss_refusal(crate::convert::is_loss_refusal(error.kind()));
            return Err(relabel_staged(&conversion_failure(&error), staged_path));
        }
    };
    if verify {
        iqleb_core::check_published(&input_path, &output, format, &options, report.rows)
            .map_err(|error| relabel_staged(&error.to_string(), staged_path))?;
    }
    relabel_report_notes(&mut report, staged_path);
    print_report_advisories(&report, None);
    out(format_args!(
        "{} → {}{}{}{}",
        display_text(&input_label),
        display_path(&output),
        conversion_suffix(&report, format),
        if verify {
            verified_suffix(&report)
        } else {
            String::new()
        },
        replaced_suffix(replaced)
    ));
    Ok(())
}

mod refusals;
mod relabel;
mod staging;
mod writer;

pub(crate) use self::refusals::*;
use self::relabel::*;
use self::staging::*;
use self::writer::*;

#[cfg(test)]
mod tests;
