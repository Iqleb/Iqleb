use indicatif::{ProgressBar, ProgressStyle};
use std::path::{Path, PathBuf};
use std::time::Duration;

use iqleb_cli::TargetFormat;
use iqleb_core::{
    allowed_outputs, convert_on_existing, default_output_format, Codec, Compression,
    ConvertOptions, ConvertReport, CsvOptions, DelimitedOutputOptions, Detail, Family,
    ImageOptions, InputEncoding, InputFormat, IqlebError, NoteDetail, NoteKind, Ours, OutputFormat,
    Progress, SheetSelector,
};

use crate::addon::Told;
use crate::batch::PlanError;
use crate::convert::CANCELLATION;
use crate::existing::{refusal, replaced_suffix, IfExists};
use crate::inputs::default_output_for;
use crate::output::{
    conversion_suffix, diagnostic, display_path, display_text, group_digits, human_bytes,
    json_aware, json_aware_plan, out, print_batch_json, print_report_advisories, verified_suffix,
    JobResult,
};

#[allow(clippy::too_many_arguments)]
pub(crate) fn convert_one(
    input: &Path,
    output: Option<PathBuf>,
    to: Option<TargetFormat>,
    output_compression: Option<iqleb_cli::OutputCompression>,
    codec: Codec,
    row_group_size: usize,
    jobs: Option<usize>,
    sheet: Option<SheetSelector>,
    verify: bool,
    csv: CsvOptions,
    delimited: DelimitedOutputOptions,
    image: ImageOptions,
    pdf: iqleb_core::PdfPageOptions,
    output_dir: Option<&Path>,
    if_exists: IfExists,
    json: bool,
) -> Result<(), String> {
    (|| {
        if let Some(output) = output.as_deref() {
            reject_trailing_separator_output(input, output, json)?;
        }
        let wish = crate::addon::Wish {
            to,
            output: output.as_deref(),
            output_dir,
            source_root: None,
            quality: image.quality(),
            if_exists,
        };
        if let Some(plan) = crate::addon::plan(input, &wish) {
            let plan = json_aware_plan(plan, json, input, output.as_deref())?;
            return convert_one_with_addon(input, &plan, json);
        }
        let format = json_aware_plan(crate::inputs::input_format(input), json, input, None)?;
        let refined = crate::refine::refined_format(
            input,
            format,
            &csv,
            explicit_target(to, output.as_deref()),
        );
        let format = refined.as_ref().map_or(format, |refined| *refined);
        if let Some(error) = refined.err().or_else(|| matrix_refusal(format, to)) {
            if json {
                print_batch_json(
                    vec![JobResult::failed_core(input, output.as_deref(), &error)],
                    1,
                );
            }
            return Err(conversion_failure(&error));
        }
        json_aware(
            iqleb_cli::column_types::refuse_unless_delimited(input, format, &csv),
            json,
            input,
            None,
        )?;
        let to = json_aware(
            conversion_target(format, to, output.as_deref()),
            json,
            input,
            None,
        )?;
        json_aware_plan(
            self_conversion_refusal(input, format, to),
            json,
            input,
            output.as_deref(),
        )?;
        json_aware(
            crate::inputs::reject_max_size_off_jpeg_image(format, to, image.max_bytes().is_some()),
            json,
            input,
            None,
        )?;
        json_aware(
            crate::inputs::reject_fail_on_loss_document(&input.display().to_string(), format, to),
            json,
            input,
            None,
        )?;
        json_aware(
            crate::inputs::reject_stream_selection_off_video(format),
            json,
            input,
            None,
        )?;
        if verify {
            json_aware(
                check_verifiable(&input.display().to_string(), format, to),
                json,
                input,
                None,
            )?;
        }
        if sheet.is_some() {
            json_aware(
                crate::fanout::check_selector(
                    input,
                    (format, Some(to)),
                    crate::fanout::SELECTOR_FLAGS,
                ),
                json,
                input,
                None,
            )?;
        }
        let output = match output {
            Some(path) => json_aware(
                crate::inputs::apply_output_compression(path, to, output_compression),
                json,
                input,
                None,
            )?,
            None => json_aware_plan(
                default_output_for(input, to, output_dir, output_compression, false),
                json,
                input,
                None,
            )?,
        };

        let report_skipped = || {
            if json {
                print_batch_json(vec![JobResult::skipped(input, &output)], 1);
            } else {
                out(format_args!(
                    "{} → {} (skipped: already exists)",
                    display_path(input),
                    display_path(&output)
                ));
            }
        };
        if if_exists == IfExists::Skip
            && crate::inputs::check_output_is_not_source(input, &output, format).is_ok()
            && iqleb_core::output_path_exists(&output)
        {
            report_skipped();
            return Ok(());
        }

        if let Err(error) = iqleb_core::validate_output_path(&output)
            .and_then(|()| crate::inputs::check_output_is_not_source(input, &output, format))
        {
            if json {
                print_batch_json(
                    vec![JobResult::failed_core(input, Some(&output), &error)],
                    1,
                );
            }
            return Err(conversion_failure(&error));
        }

        let report_occupied = |existing: &Path| {
            if json {
                print_batch_json(vec![JobResult::occupied(input, &output, existing)], 1);
            }
            Err(refusal(existing))
        };
        if if_exists.refuses(input, &output, format) {
            return report_occupied(&output);
        }

        crate::maturity::announce_beta(format, to);
        let warnings = delimiter_warnings(input, format, &csv);
        for (_, warning) in &warnings {
            diagnostic(format_args!("{}", display_text(warning)));
        }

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
            input_stands_alone: false,
        };

        let bar = if json {
            ProgressBar::hidden()
        } else {
            spinner()
        };
        bar.set_message("reading…");
        let started = std::time::Instant::now();
        if format.family() == iqleb_core::Family::Video {
            crate::video_status::announce_warnings(input, &output);
        }

        let (converted, replaced) = iqleb_core::watch_replaced(&output, || {
            convert_with_progress(input, &output, &options, if_exists, &bar, format, started)
        });
        let mut report = match converted {
            Ok(report) => report,
            Err(error) => {
                bar.finish_and_clear();
                if if_exists == IfExists::Skip && error.is_destination_occupied() {
                    report_skipped();
                    return Ok(());
                }
                if let Some(existing) = if_exists.refused_path(&error) {
                    return report_occupied(existing);
                }
                crate::convert::record_loss_refusal(crate::convert::is_loss_refusal(error.kind()));
                if json {
                    print_batch_json(
                        vec![JobResult::failed_core(input, Some(&output), &error)
                            .with_replaced(replaced)],
                        1,
                    );
                }
                return Err(conversion_failure(&error));
            }
        };

        if verify {
            bar.set_message("verifying…");
            if let Err(error) =
                iqleb_core::check_published(input, &output, format, &options, report.rows)
            {
                bar.finish_and_clear();
                if json {
                    print_batch_json(
                        vec![JobResult::failed_core(input, Some(&output), &error)
                            .with_replaced(replaced)],
                        1,
                    );
                }
                return Err(error.to_string());
            }
        }
        if verify {
            crate::verify_level::mark_counts(&mut report);
        }
        bar.finish_and_clear();

        if json {
            prepend_warnings(&mut report, warnings);
            let column_types = iqleb_cli::column_types::ColumnTypesReport::new(
                &options.csv.column_types,
                &report.note_details,
            );
            print_batch_json(
                vec![JobResult::converted(input, &output, format, to, report)
                    .with_column_types(column_types)
                    .with_replaced(replaced)],
                1,
            );
            return Ok(());
        }

        out(format_args!(
            "{} → {}{}{}{}",
            display_path(input),
            display_path(&output),
            conversion_suffix(&report, format),
            if verify {
                verified_suffix(&report)
            } else {
                String::new()
            },
            replaced_suffix(replaced)
        ));
        if to == OutputFormat::Parquet && report.input_bytes > 0 {
            if report.input_bytes >= report.output_bytes {
                out(format_args!(
                    "{} → {} ({:.1}× smaller)",
                    human_bytes(report.input_bytes),
                    human_bytes(report.output_bytes),
                    report.input_bytes as f64 / report.output_bytes.max(1) as f64
                ));
            } else {
                out(format_args!(
                    "{} → {}",
                    human_bytes(report.input_bytes),
                    human_bytes(report.output_bytes)
                ));
            }
        }
        print_report_advisories(&report, None);
        Ok(())
    })()
    .map_err(|error| {
        if json {
            "1 of 1 conversions failed.".to_string()
        } else {
            error
        }
    })
}

fn convert_one_with_addon(
    input: &Path,
    plan: &crate::addon::AddonPlan,
    json: bool,
) -> Result<(), String> {
    let bar = if json {
        ProgressBar::hidden()
    } else {
        crate::addon::announce(std::iter::once(plan));
        spinner()
    };
    bar.set_message(format!("{}…", display_text(&plan.label())));
    let mut failure = None;
    let mut lines = Vec::new();
    let result = crate::addon::run(plan, input, &mut |told| lines.push(told), |_| {});
    bar.finish_and_clear();
    crate::convert::record_loss_refusal(result.is_loss_refusal());
    let failed = result.status == crate::output::JobStatus::Failed;
    if json {
        print_batch_json(vec![result], 1);
        return if failed { Err(String::new()) } else { Ok(()) };
    }
    for line in lines {
        match line {
            Told::Out(line) => out(format_args!("{line}")),
            Told::Diagnostic(line) if failed => failure = Some(line),
            Told::Diagnostic(line) => diagnostic(format_args!("{}", display_text(&line))),
        }
    }
    failure.map_or(Ok(()), Err)
}

fn convert_with_progress(
    input: &Path,
    output: &Path,
    options: &ConvertOptions,
    if_exists: IfExists,
    bar: &ProgressBar,
    format: InputFormat,
    started: std::time::Instant,
) -> Result<iqleb_core::ConvertReport, IqlebError> {
    let to = options.to;
    convert_on_existing(
        input,
        output,
        options,
        if_exists.on_existing(),
        &CANCELLATION,
        |progress| report_progress(bar, format, to, started, progress),
    )
}

fn report_progress(
    bar: &ProgressBar,
    format: InputFormat,
    to: OutputFormat,
    started: std::time::Instant,
    progress: Progress,
) {
    if format.family() == iqleb_core::Family::Document {
        bar.set_message(document_progress_message(format, progress.fraction()));
    } else if format.family() == iqleb_core::Family::Video {
        bar.set_message(crate::video_status::progress_line(
            progress.fraction(),
            started.elapsed(),
        ));
    } else if to == OutputFormat::Pdf {
        bar.set_message(match progress.fraction() {
            Some(fraction) => format!("writing PDF · {:.0}%", fraction * 100.0),
            None => "writing PDF…".to_owned(),
        });
    } else {
        let rows = group_digits(progress.rows);
        bar.set_message(match progress.fraction() {
            Some(fraction) => {
                format!("{rows} rows converted · {:.0}%", fraction * 100.0)
            }
            None => format!("{rows} rows converted"),
        });
    }
}

fn document_progress_message(format: InputFormat, fraction: Option<f64>) -> String {
    match format {
        InputFormat::Markdown => "converting Markdown…".to_owned(),
        InputFormat::PlainText => "converting plain text…".to_owned(),
        InputFormat::Html => "converting HTML…".to_owned(),
        InputFormat::Asciidoc | InputFormat::Rst => "converting markup…".to_owned(),
        InputFormat::Epub => "converting EPUB…".to_owned(),
        InputFormat::Odt => "converting ODT…".to_owned(),
        InputFormat::Fb2 => "converting FictionBook…".to_owned(),
        InputFormat::Rtf => "converting RTF…".to_owned(),
        InputFormat::Rtfd => "converting RTFD…".to_owned(),
        InputFormat::TextClipping => "converting text clipping…".to_owned(),
        InputFormat::Ipynb => "converting notebook…".to_owned(),
        InputFormat::Eml | InputFormat::Mbox => "converting mail…".to_owned(),
        _ => match fraction {
            Some(fraction) => format!("reflowing document · {:.0}%", fraction * 100.0),
            None => "reading PDF…".to_owned(),
        },
    }
}

pub(crate) fn spinner() -> ProgressBar {
    let bar = ProgressBar::new_spinner();
    bar.set_style(
        ProgressStyle::with_template("{spinner} {msg}")
            .expect("static template")
            .tick_chars("⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏ "),
    );
    steady_tick(&bar, "iqleb-spin");
    bar
}

pub(crate) fn steady_tick(bar: &ProgressBar, name: &str) {
    let weak = bar.downgrade();
    let _ = std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            while weak.upgrade().map(|bar| bar.tick()).is_some() {
                std::thread::sleep(Duration::from_millis(100));
            }
        });
}

mod checks;
mod target;

pub(crate) use self::checks::*;
pub(crate) use self::target::*;

#[cfg(test)]
mod tests;
