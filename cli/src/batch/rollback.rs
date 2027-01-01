use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use super::{BatchJob, PlanError};
use crate::existing::IfExists;
use crate::output::{diagnostic, display_path, pluralize, JobResult, JobStatus};

type Planned = Vec<(PathBuf, Result<BatchJob, PlanError>)>;

fn is_slide_set(job: &BatchJob) -> bool {
    job.fanout && job.format.family() == iqleb_core::Family::Presentation
}

pub(crate) fn blocked_slide_sets(planned: &Planned, if_exists: IfExists) -> BTreeSet<PathBuf> {
    planned
        .iter()
        .filter_map(|(input, plan)| Some((input, plan.as_ref().ok()?)))
        .filter(|(input, job)| {
            !crate::convert::keep_partial()
                && is_slide_set(job)
                && if_exists.refuses(input, &job.output, job.format)
        })
        .map(|(input, _)| input.clone())
        .collect()
}

pub(super) fn existing_slide_outputs(planned: &Planned) -> HashSet<PathBuf> {
    planned
        .iter()
        .filter_map(|(_, plan)| plan.as_ref().ok())
        .filter(|job| is_slide_set(job) && iqleb_core::output_path_exists(&job.output))
        .map(|job| job.output.clone())
        .collect()
}

pub(super) fn roll_back_slide_sets(
    planned: &Planned,
    results: Vec<JobResult>,
    kept: &HashSet<PathBuf>,
    json: bool,
) -> Vec<JobResult> {
    let failed: HashSet<&Path> = planned
        .iter()
        .zip(&results)
        .filter(|((_, plan), result)| {
            result.status == JobStatus::Failed && plan.as_ref().is_ok_and(is_slide_set)
        })
        .map(|((input, _), _)| input.as_path())
        .collect();
    let mut removed: Vec<(&Path, usize)> = Vec::new();
    let results = planned
        .iter()
        .zip(results)
        .map(|((input, plan), result)| match plan {
            Ok(job)
                if result.status == JobStatus::Converted
                    && is_slide_set(job)
                    && failed.contains(input.as_path())
                    && !kept.contains(&job.output)
                    && std::fs::remove_file(&job.output).is_ok() =>
            {
                match removed.iter_mut().find(|(deck, _)| *deck == input.as_path()) {
                    Some((_, count)) => *count += 1,
                    None => removed.push((input.as_path(), 1)),
                }
                JobResult::failed(
                    input,
                    Some(&job.output),
                    "removed: a later slide of the deck failed or the run was cancelled (--keep-partial keeps the slides already written)".to_string(),
                )
            }
            _ => result,
        })
        .collect();
    if !json {
        for (input, count) in removed {
            diagnostic(format_args!(
                "Removed {} written for '{}' by this run; --keep-partial keeps them.",
                pluralize(count as u64, "slide image", "slide images"),
                display_path(input)
            ));
        }
    }
    results
}
