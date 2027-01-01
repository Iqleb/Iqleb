use iqleb_core::{convert_on_existing, Detail, IqlebError, Ours};

use super::collisions::sheet_name;
use super::log::JobLog;
use super::BatchJob;
use crate::convert::CANCELLATION;
use crate::existing::{refusal, replaced_suffix, IfExists};
use crate::output::{
    conversion_suffix, display_path, display_text, failure_text, report_advisories,
    verified_suffix, JobResult,
};
use crate::single::{conversion_failure, delimiter_warnings, prepend_warnings};

pub(super) fn run_job(
    job: &BatchJob,
    verify: bool,
    if_exists: IfExists,
    json: bool,
    log: &mut JobLog,
) -> JobResult {
    if let Some(root) = &job.mirror_root {
        if let Err(message) = crate::inputs::contained_output_dir(&job.output, root) {
            let message = format!("{}: {message}", job.input.display());
            if !json {
                log.diagnostic(failure_line(job, &message));
            }
            return JobResult::failed(&job.input, Some(&job.output), message);
        }
    }
    if let Err(error) = iqleb_core::validate_output_path(&job.output) {
        if json {
            return JobResult::failed_core(&job.input, Some(&job.output), &error);
        }
        let message = conversion_failure(&error);
        let name = job.input.display().to_string();
        let message = if message.contains(&name) {
            message
        } else {
            format!("{name}: {message}")
        };
        log.diagnostic(failure_line(job, &message));
        return JobResult::failed(&job.input, Some(&job.output), message);
    }
    let occupied = |existing: &std::path::Path, log: &mut JobLog| {
        if !json {
            let name = job.input.display();
            log.diagnostic(failure_line(job, &format!("{name}: {}", refusal(existing))));
        }
        JobResult::occupied(&job.input, &job.output, existing)
    };
    if if_exists.refuses(&job.input, &job.output, job.format) {
        return occupied(&job.output, log);
    }
    crate::maturity::announce_beta(job.format, job.options.to);
    let warnings = delimiter_warnings(&job.input, job.format, &job.options.csv);
    for (_, warning) in &warnings {
        log.diagnostic(display_text(warning));
    }
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        iqleb_core::watch_replaced(&job.output, || {
            convert_on_existing(
                &job.input,
                &job.output,
                &job.options,
                if_exists.on_existing(),
                &CANCELLATION,
                |_| {},
            )
            .and_then(|mut report| {
                if verify {
                    iqleb_core::check_published(
                        &job.input,
                        &job.output,
                        job.format,
                        &job.options,
                        report.rows,
                    )?;
                    crate::verify_level::mark_counts(&mut report);
                }
                Ok(report)
            })
        })
    }));
    let Ok((outcome, replaced)) = outcome else {
        let message = format!(
            "{}: internal error while converting this file",
            job.input.display()
        );
        if !json {
            log.diagnostic(failure_line(job, &message));
        }
        return JobResult::failed(&job.input, Some(&job.output), message);
    };
    match outcome {
        Ok(mut report) => {
            if !json {
                log.out(format!(
                    "{} → {}{}{}{}",
                    display_path(&job.input),
                    display_path(&job.output),
                    conversion_suffix(&report, job.format),
                    if verify {
                        verified_suffix(&report)
                    } else {
                        String::new()
                    },
                    replaced_suffix(replaced)
                ));
                log.diagnostics(report_advisories(&report, Some(&job.input)));
            }
            if json {
                prepend_warnings(&mut report, warnings);
            }
            let column_types = iqleb_cli::column_types::ColumnTypesReport::new(
                &job.options.csv.column_types,
                &report.note_details,
            );
            JobResult::converted(&job.input, &job.output, job.format, job.options.to, report)
                .with_column_types(column_types)
                .with_replaced(replaced)
        }
        Err(error) if if_exists == IfExists::Skip && error.is_destination_occupied() => {
            if !json {
                log.out(format!(
                    "{} → {} (skipped: already exists)",
                    display_path(&job.input),
                    display_path(&job.output)
                ));
            }
            JobResult::skipped(&job.input, &job.output)
        }
        Err(error) if job.skip_empty_sheet && is_empty_sheet(&error) => {
            let sheet = sheet_name(job).unwrap_or_default();
            if !json {
                log.out(format!(
                    "{} → sheet '{}' skipped: empty",
                    display_path(&job.input),
                    display_text(sheet)
                ));
            }
            JobResult::skipped_with_reason(&job.input, error.to_string())
        }
        Err(error) => {
            if let Some(existing) = if_exists.refused_path(&error) {
                return occupied(existing, log);
            }
            let message = failure_text(&error);
            let name = job.input.display().to_string();
            let message = if message.contains(&name) {
                message
            } else {
                format!("{name}: {message}")
            };
            if !json && !CANCELLATION.is_cancelled() {
                log.diagnostic(failure_line(job, &message));
            }
            JobResult::failed_core(&job.input, Some(&job.output), &error).with_replaced(replaced)
        }
    }
}

fn failure_line(job: &BatchJob, message: &str) -> String {
    if !job.fanout {
        return display_text(message);
    }
    let name = job.input.display().to_string();
    let reason = message
        .strip_prefix(&format!("{name}: "))
        .or_else(|| message.strip_prefix(&format!("Failed while reading '{name}': ")))
        .unwrap_or(message);
    format!(
        "{} → {}: {}",
        display_path(&job.input),
        display_path(&job.output),
        display_text(reason)
    )
}

#[cfg(debug_assertions)]
pub(super) fn delay_for_test(index: usize) {
    use std::time::Duration;
    let Ok(spec) = std::env::var("IQLEB_BATCH_TEST_DELAY_MS") else {
        return;
    };
    for (job, millis) in spec.split(',').filter_map(|entry| entry.split_once(':')) {
        if job.parse() == Ok(index) {
            std::thread::sleep(Duration::from_millis(millis.parse().unwrap_or(0)));
        }
    }
}

fn is_empty_sheet(error: &IqlebError) -> bool {
    matches!(
        error,
        IqlebError::EmptyInput { detail: Detail::Ours(ours), .. }
            if matches!(**ours, Ours::SheetIsEmpty { .. })
    )
}
