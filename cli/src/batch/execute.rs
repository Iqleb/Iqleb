use indicatif::{ProgressBar, ProgressStyle};
use std::path::PathBuf;

use iqleb_core::map_frames;

use super::collisions::{check_output_collisions, directory_merges_case};
#[cfg(debug_assertions)]
use super::job::delay_for_test;
use super::job::run_job;
use super::log::{JobLog, OrderedLog};
use super::rollback::{blocked_slide_sets, existing_slide_outputs, roll_back_slide_sets};
use super::{message_naming, named_message, BatchJob, PlanError};
use crate::addon::Told;
use crate::convert::CANCELLATION;
use crate::existing::{IfExists, SET_NOT_WRITTEN};
use crate::output::{
    diagnostic, display_path, display_text, out, print_batch_json, JobResult, JobStatus,
};
use crate::single::check_verifiable;

#[allow(clippy::too_many_arguments)]
pub(crate) fn execute_batch(
    planned: Vec<(PathBuf, Result<BatchJob, PlanError>)>,
    jobs: Option<usize>,
    verify: bool,
    if_exists: IfExists,
    json: bool,
    unit: &str,
    summary: impl Fn(usize, usize) -> String,
) -> Result<(), String> {
    let total = planned.len();
    if verify {
        for job in planned.iter().filter_map(|(_, plan)| plan.as_ref().ok()) {
            check_verifiable(&job.input.display().to_string(), job.format, job.options.to)?;
        }
    }
    check_output_collisions(&planned, directory_merges_case)?;

    let jobs = jobs.unwrap_or_else(|| {
        std::thread::available_parallelism()
            .map(|available| available.get())
            .unwrap_or(1)
    });
    if !json {
        crate::addon::announce(planned.iter().filter_map(|(_, plan)| match plan {
            Err(PlanError::NeedsAddon(plan)) => Some(plan.as_ref()),
            _ => None,
        }));
    }
    let bar = batch_progress(total, json, unit, "iqleb-batch");
    let preexisting = existing_slide_outputs(&planned);

    let blocked = blocked_slide_sets(&planned, if_exists);
    let ordered = OrderedLog::new(&bar);
    let run = |(index, (input, plan)): &(usize, &(PathBuf, Result<BatchJob, PlanError>))| {
        #[cfg(debug_assertions)]
        delay_for_test(*index);
        let mut log = JobLog::default();
        let result = match plan {
            Ok(job)
                if if_exists == IfExists::Skip && iqleb_core::output_path_exists(&job.output) =>
            {
                if !json {
                    log.out(format!(
                        "{} → {} (skipped: already exists)",
                        display_path(input),
                        display_path(&job.output)
                    ));
                }
                JobResult::skipped(input, &job.output)
            }
            Ok(job) if blocked.contains(input) && !iqleb_core::output_path_exists(&job.output) => {
                JobResult::failed(input, Some(&job.output), SET_NOT_WRITTEN.to_owned())
            }
            Ok(job) => run_job(job, verify, if_exists, json, &mut log),
            Err(PlanError::NeedsAddon(plan)) => {
                let mut tell = |told| match told {
                    Told::Out(line) if !json => log.out(line),
                    Told::Diagnostic(line) if !json => log.diagnostic(display_text(&line)),
                    _ => {}
                };
                crate::addon::run(plan, input, &mut tell, |_| {})
            }
            Err(PlanError::Message(message)) => {
                if !json {
                    log.diagnostic(display_text(&message_naming(input, message)));
                }
                JobResult::failed(input, None, message.clone())
            }
            Err(PlanError::Core(error)) => {
                let message = named_message(input, error);
                if !json {
                    log.diagnostic(display_text(&message));
                }
                JobResult::failed_core(input, None, error).with_error(message)
            }
        };
        ordered.submit(*index, log);
        bar.inc(1);
        result
    };
    let indexed: Vec<_> = planned.iter().enumerate().collect();
    let results = map_frames(
        &indexed,
        jobs,
        |(_, (_, plan))| plan.as_ref().ok().map(|job| job.input.as_path()),
        run,
    );
    ordered.finish();
    bar.finish_and_clear();
    if !json {
        for input in &blocked {
            diagnostic(format_args!("{}: {SET_NOT_WRITTEN}", display_path(input)));
        }
    }
    let only_loss_refusals = results
        .iter()
        .filter(|result| result.status == JobStatus::Failed)
        .all(JobResult::is_loss_refusal);
    let results = if crate::convert::keep_partial() {
        results
    } else {
        roll_back_slide_sets(&planned, results, &preexisting, json)
    };

    let addons = planned
        .iter()
        .any(|(_, plan)| matches!(plan, Err(PlanError::NeedsAddon(_))));
    let results: Vec<_> = results
        .into_iter()
        .zip(&planned)
        .map(|(result, (_, plan))| match plan {
            Ok(_) if addons => result.with_provider(iqleb_core::Provider::BuiltIn),
            _ => result,
        })
        .collect();
    let failed = results
        .iter()
        .filter(|result| result.status == JobStatus::Failed)
        .count();
    let skipped = results
        .iter()
        .filter(|result| result.status == JobStatus::Skipped)
        .count();
    let blank_only = skipped > 0
        && results
            .iter()
            .all(|result| result.status == JobStatus::Skipped && result.reason().is_some());
    let blank_message = blank_only.then(|| blank_only_message(&results, total));
    if json {
        print_batch_json(results, total);
    } else if failed == 0 && !blank_only {
        out(format_args!("{}", summary(total - skipped, skipped)));
    }

    if let Some(message) = blank_message {
        Err(message)
    } else if failed > 0 && CANCELLATION.is_cancelled() {
        Err(format!(
            "Cancelled after {} of {total} conversions — nothing was written for the rest.",
            total - failed
        ))
    } else if failed > 0 {
        crate::convert::record_loss_refusal(only_loss_refusals);
        Err(format!("{failed} of {total} conversions failed."))
    } else {
        Ok(())
    }
}

fn blank_only_message(results: &[JobResult], total: usize) -> String {
    let mut inputs: Vec<&str> = results.iter().map(JobResult::input).collect();
    inputs.sort_unstable();
    inputs.dedup();
    let sheets = if total == 1 { "sheet" } else { "sheets" };
    match inputs.as_slice() {
        [input] => format!(
            "No sheet in '{}' has data: {total} {sheets} skipped.",
            display_text(input)
        ),
        _ => format!(
            "No sheet in any of the {} inputs has data: {total} {sheets} skipped.",
            inputs.len()
        ),
    }
}

pub(super) fn batch_progress(total: usize, json: bool, unit: &str, ticker: &str) -> ProgressBar {
    if json {
        return ProgressBar::hidden();
    }
    let bar = ProgressBar::new(total as u64);
    bar.set_style(
        ProgressStyle::with_template(&format!("{{spinner}} {{pos}}/{{len}} {unit}"))
            .expect("valid template")
            .tick_chars("⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏ "),
    );
    crate::single::steady_tick(&bar, ticker);
    bar
}
