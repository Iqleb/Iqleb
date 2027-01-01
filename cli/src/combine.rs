use std::path::{Path, PathBuf};

use indicatif::ProgressBar;
use iqleb_core::{
    convert_images_to_icon, convert_images_to_pdf, ConvertOptions, ConvertReport, Family,
    ImageOptions, InputFormat, IqlebError, OutputFormat, PdfPageOptions, SheetSelector,
};

use crate::convert::CANCELLATION;
use crate::existing::{is_file, refusal, replaced_suffix, IfExists};
use crate::output::{
    conversion_suffix, display_path, out, print_batch_json, print_report_advisories, JobResult,
};
use crate::single::{conversion_failure, reject_trailing_separator_output, spinner};

pub(crate) struct CombineRequest {
    pub(crate) inputs: Vec<PathBuf>,
    pub(crate) output: PathBuf,
    pub(crate) target: OutputFormat,
    pub(crate) sheet: Option<SheetSelector>,
    pub(crate) image: ImageOptions,
    pub(crate) pdf: PdfPageOptions,
    pub(crate) if_exists: IfExists,
    pub(crate) json: bool,
}

pub(crate) fn combine_target(to: Option<OutputFormat>, output: Option<&Path>) -> OutputFormat {
    if let Some(to) = to {
        return to;
    }
    let extension = output
        .and_then(Path::extension)
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("ico") => OutputFormat::Ico,
        Some("icns") => OutputFormat::Icns,
        _ => OutputFormat::Pdf,
    }
}

fn kind(target: OutputFormat) -> &'static str {
    match target {
        OutputFormat::Ico => "an ICO",
        OutputFormat::Icns => "an ICNS",
        _ => "a PDF",
    }
}

pub(crate) fn reject_combine_conflicts(
    to: Option<OutputFormat>,
    piping: bool,
    output: Option<&Path>,
    compressed: bool,
) -> Result<(), String> {
    if piping {
        return Err(
            "--combine reads image files and writes one PDF, ICO or ICNS file, so it can't be combined with stdin/stdout piping."
                .to_string(),
        );
    }
    if let Some(to) = to.filter(|to| {
        !matches!(
            to,
            OutputFormat::Pdf | OutputFormat::Ico | OutputFormat::Icns
        )
    }) {
        return Err(format!(
            "--combine writes a PDF, ICO or ICNS file, so --to must be pdf, ico or icns or left out (got {to})."
        ));
    }
    let target = combine_target(to, output);
    if compressed {
        return Err(format!(
            "--output-compression doesn't apply to {} output.",
            target.token().to_ascii_uppercase()
        ));
    }
    let extension = target.token();
    let names_target = output
        .and_then(Path::extension)
        .is_some_and(|name| name.eq_ignore_ascii_case(extension));
    if !names_target {
        return Err(format!(
            "--combine writes {} file, so -o must name a .{extension} file (for example, -o album.{extension}).",
            kind(target)
        ));
    }
    Ok(())
}

pub(crate) fn input_refusal(
    inputs: &[PathBuf],
    output: &Path,
    target: OutputFormat,
    image: ImageOptions,
) -> Option<(JobResult, String)> {
    let first = inputs.first()?;
    let formats: Vec<(&PathBuf, InputFormat)> = inputs
        .iter()
        .filter_map(|input| Some((input, InputFormat::from_path(input).ok()?)))
        .collect();
    if let Some((input, from)) = formats
        .iter()
        .find(|(_, format)| format.family() != Family::Image)
    {
        let error = IqlebError::UnsupportedConversion {
            from: *from,
            to: target,
        };
        let message = format!(
            "--combine takes only image files, and '{}' is not one ({from}).",
            input.display()
        );
        let failed = JobResult::failed_core(first, Some(output), &error);
        return Some((failed.with_error(message.clone()), message));
    }
    let needs_only_svg = target == OutputFormat::Pdf
        || formats
            .iter()
            .all(|(_, format)| *format != InputFormat::Svg);
    formats.iter().find_map(|(input, format)| {
        if let Err(message) = crate::inputs::reject_stream_selection_off_video(*format) {
            let failed = JobResult::failed(first, Some(output), message.clone());
            return Some((failed, message));
        }
        let error = crate::inputs::check_slide_dpi(input, *format, target)
            .and_then(|()| {
                if needs_only_svg {
                    crate::inputs::check_svg_size(input, *format, image)
                } else {
                    Ok(())
                }
            })
            .err()?;
        let failed = JobResult::failed_core(first, Some(output), &error);
        Some((failed, conversion_failure(&error)))
    })
}

pub(crate) fn run(request: CombineRequest) -> Result<(), String> {
    let CombineRequest {
        inputs,
        output,
        target,
        sheet,
        image,
        pdf,
        if_exists,
        json,
    } = request;
    let first = inputs.first().cloned().unwrap_or_default();
    let fail = |error: &iqleb_core::IqlebError| {
        if json {
            print_batch_json(
                vec![JobResult::failed_core(&first, Some(&output), error).with_inputs(&inputs)],
                1,
            );
        }
        conversion_failure(error)
    };
    let report_skipped = || {
        if json {
            print_batch_json(
                vec![JobResult::skipped(&first, &output).with_inputs(&inputs)],
                1,
            );
        } else {
            out(format_args!(
                "{} (skipped: already exists)",
                display_path(&output)
            ));
        }
    };
    reject_trailing_separator_output(&first, &output, json)?;
    if if_exists == IfExists::Skip && iqleb_core::output_path_exists(&output) {
        report_skipped();
        return Ok(());
    }
    if let Some((failed, message)) = input_refusal(&inputs, &output, target, image) {
        if json {
            print_batch_json(vec![failed.with_inputs(&inputs)], 1);
        }
        return Err(message);
    }
    if let Some(error) = inputs.iter().find_map(|input| {
        crate::inputs::check_output_is_not_source(input, &output, InputFormat::Png).err()
    }) {
        return Err(fail(&error));
    }
    let report_occupied = |existing: &Path| {
        if json {
            print_batch_json(
                vec![JobResult::occupied(&first, &output, existing).with_inputs(&inputs)],
                1,
            );
        }
        Err(refusal(existing))
    };
    if if_exists == IfExists::Refuse
        && is_file(&output)
        && crate::plan::combine_refusal(&inputs, &output, target, image).is_none()
    {
        return report_occupied(&output);
    }
    crate::maturity::announce_beta(
        InputFormat::from_path(&first).unwrap_or(InputFormat::Png),
        target,
    );
    let options = ConvertOptions {
        to: target,
        sheet,
        image,
        pdf,
        fail_on_loss: crate::convert::fail_on_loss(),
        slide_dpi: crate::convert::slide_dpi(),
        verify_values: crate::verify_level::values(),
        verify_structure: false,
        ..ConvertOptions::default()
    };
    let bar = if json {
        indicatif::ProgressBar::hidden()
    } else {
        spinner()
    };
    let (result, replaced) = iqleb_core::watch_replaced(&output, || {
        combine_with_progress(&inputs, &output, &options, if_exists, &bar)
    });
    bar.finish_and_clear();
    let report = match result {
        Ok(report) => report,
        Err(error) if if_exists == IfExists::Skip && error.is_destination_occupied() => {
            report_skipped();
            return Ok(());
        }
        Err(error) => {
            if let Some(existing) = if_exists.refused_path(&error) {
                return report_occupied(existing);
            }
            crate::convert::record_loss_refusal(crate::convert::is_loss_refusal(error.kind()));
            return Err(fail(&error));
        }
    };
    let format = InputFormat::from_path(&first).unwrap_or(InputFormat::Png);
    if json {
        print_batch_json(
            vec![
                JobResult::converted(&first, &output, format, target, report)
                    .with_inputs(&inputs)
                    .with_replaced(replaced),
            ],
            1,
        );
        return Ok(());
    }
    out(format_args!(
        "{} image{} → {}{}{}",
        inputs.len(),
        if inputs.len() == 1 { "" } else { "s" },
        display_path(&output),
        conversion_suffix(&report, format),
        replaced_suffix(replaced)
    ));
    print_report_advisories(&report, None);
    Ok(())
}

fn combine_with_progress(
    inputs: &[PathBuf],
    output: &Path,
    options: &ConvertOptions,
    if_exists: IfExists,
    bar: &ProgressBar,
) -> Result<ConvertReport, IqlebError> {
    let label = options.to.token().to_ascii_uppercase();
    bar.set_message(format!("writing {label}…"));
    let on_progress = |progress: iqleb_core::Progress| {
        if let Some(fraction) = progress.fraction() {
            bar.set_message(format!("writing {label} · {:.0}%", fraction * 100.0));
        }
    };
    if options.to == OutputFormat::Pdf {
        convert_images_to_pdf(
            inputs,
            output,
            options,
            if_exists.on_existing(),
            &CANCELLATION,
            on_progress,
        )
    } else {
        convert_images_to_icon(
            inputs,
            output,
            options,
            if_exists.on_existing(),
            &CANCELLATION,
            on_progress,
        )
    }
}

#[cfg(test)]
mod tests;
