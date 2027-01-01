use std::path::{Path, PathBuf};

use iqleb_cli::TargetFormat;
use iqleb_core::CsvOptions;

use super::folder::{merges_case_without_writing, oversized_output_dir};
use super::judge::{judge, refused};
use super::{PlanDocument, PlannedInput, Verdict, PLAN_VERSION};
use crate::batch::{blocked_slide_sets, check_output_collisions};
use crate::existing::{IfExists, SET_NOT_WRITTEN};
use crate::inputs::check_output_dir_is_folder;
use crate::output::{display_text, out};
use crate::single::{check_verifiable, trailing_separator_refusal};

fn label(result: &PlannedInput) -> String {
    match (&result.inputs, &result.part) {
        (Some(inputs), _) => inputs
            .iter()
            .map(|input| display_text(input))
            .collect::<Vec<_>>()
            .join(", "),
        (None, Some(part)) => format!(
            "{} [{} '{}']",
            display_text(&result.input),
            part.unit,
            display_text(&part.part)
        ),
        (None, None) => display_text(&result.input),
    }
}

fn render(plan: &PlanDocument) {
    for result in &plan.results {
        let input = label(result);
        let output = result.output.as_deref().map(display_text);
        let line = match (result.status, output, &result.error) {
            (Verdict::WouldConvert, Some(output), _) => {
                let blank = result
                    .part
                    .as_ref()
                    .and_then(|part| part.blank)
                    .map_or_else(String::new, |blank| format!("; blank: {blank}"));
                let replacing = if result.replaces {
                    ", replacing the existing file"
                } else {
                    ""
                };
                format!("{input} → {output} (would convert{replacing}{blank})")
            }
            (Verdict::WouldSkip, Some(output), _) => {
                format!("{input} → {output} (would skip: already exists)")
            }
            (_, Some(output), Some(error)) => {
                format!("{input} → {output}: refused: {}", display_text(error))
            }
            (_, _, error) => format!(
                "{input}: refused: {}",
                display_text(error.as_deref().unwrap_or_default())
            ),
        };
        out(format_args!("{line}"));
        if let Some(plan) = &result.plan {
            out(format_args!("  plan: {}", display_text(plan)));
        }
        if let Some(column_types) = &result.column_types {
            out(format_args!(
                "  schema: {}",
                display_text(&column_types.summary())
            ));
        }
        for warning in &result.warnings {
            out(format_args!("  warning: {}", display_text(warning)));
        }
    }
    out(format_args!(
        "{} would convert, {} would skip, {} refused (dry run: nothing was written)",
        plan.would_convert, plan.would_skip, plan.refused
    ));
}

#[allow(clippy::too_many_arguments)]
pub(super) fn report(
    planned: crate::fanout::PlannedJobs,
    batch: bool,
    inputs: &[PathBuf],
    output: Option<&Path>,
    to: Option<TargetFormat>,
    verify: bool,
    csv: &CsvOptions,
    output_dir: Option<&Path>,
    if_exists: IfExists,
    json: bool,
) -> Result<(), String> {
    let aborted = output_dir
        .filter(|_| crate::convert::can_convert_any(inputs, to, verify, csv))
        .and_then(|directory| {
            check_output_dir_is_folder(directory)
                .err()
                .or_else(|| oversized_output_dir(directory))
        });
    let verify_refusal = verify
        .then(|| {
            planned
                .iter()
                .filter_map(|(_, plan)| plan.as_ref().ok())
                .find_map(|job| {
                    check_verifiable(&job.input.display().to_string(), job.format, job.options.to)
                        .err()
                })
        })
        .flatten();
    let separator =
        output.and_then(|output| trailing_separator_refusal(output).map(|(_, message)| message));
    let batch_collision = batch
        .then(|| check_output_collisions(&planned, merges_case_without_writing).err())
        .flatten();
    let collision = if batch {
        verify_refusal.or(separator).or(batch_collision)
    } else {
        separator.or(verify_refusal)
    };
    let blocked = blocked_slide_sets(&planned, if_exists);
    let results: Vec<PlannedInput> = planned
        .iter()
        .map(|(input, plan)| {
            let result = judge(
                input,
                plan,
                aborted.as_deref(),
                collision.as_deref(),
                output.is_some(),
                if_exists,
            );
            match plan {
                Ok(job) if result.status == Verdict::WouldConvert && blocked.contains(input) => {
                    refused(input, Some(job), SET_NOT_WRITTEN.to_owned())
                }
                _ => result,
            }
        })
        .collect();
    emit(results, json)
}

pub(super) fn emit(results: Vec<PlannedInput>, json: bool) -> Result<(), String> {
    let count = |status| {
        results
            .iter()
            .filter(|result| result.status == status)
            .count()
    };
    let plan = PlanDocument {
        plan: PLAN_VERSION,
        total: results.len(),
        would_convert: count(Verdict::WouldConvert),
        would_skip: count(Verdict::WouldSkip),
        refused: count(Verdict::Refused),
        results,
    };
    if json {
        out(format_args!(
            "{}",
            serde_json::to_string_pretty(&plan).map_err(|error| error.to_string())?
        ));
    } else {
        render(&plan);
    }
    match plan.refused {
        0 => Ok(()),
        refused => Err(format!(
            "{refused} of {} conversions would be refused.",
            plan.total
        )),
    }
}
