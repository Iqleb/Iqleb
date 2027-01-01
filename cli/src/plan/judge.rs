use std::path::Path;

use iqleb_cli::TargetFormat;
use iqleb_core::video::{
    Container, PlanDescription, SystemDiskSpace, VideoError, VideoOptions, VideoPreview,
};
use iqleb_core::{CsvOptions, Detail, Family, ImageOptions, IqlebError, Ours, SheetSelector};

use super::folder::{unusable_folder, unwritable_destination};
use super::{planned_part, PlannedInput, Verdict};
use crate::addon::AddonPlan;
use crate::batch::{BatchJob, PlanError};
use crate::existing::{is_file, refusal, IfExists};
use crate::output::path_text;
use crate::single::{
    check_verifiable, conversion_failure, conversion_target, explicit_target,
    self_conversion_refusal, trailing_separator_refusal,
};

pub(super) fn refused(input: &Path, job: Option<&BatchJob>, error: String) -> PlannedInput {
    PlannedInput {
        input: path_text(input),
        inputs: None,
        part: job.and_then(planned_part),
        output: job.map(|job| path_text(&job.output)),
        to: job.map(|job| job.options.to.token()),
        status: Verdict::Refused,
        replaces: false,
        reason: None,
        error: Some(error),
        plan: None,
        warnings: Vec::new(),
        column_types: None,
    }
}

pub(super) fn single_input_refusal(
    input: &Path,
    output: Option<&Path>,
    to: Option<TargetFormat>,
    sheet: Option<&SheetSelector>,
    verify: bool,
    csv: &CsvOptions,
    image: ImageOptions,
) -> Result<(), PlanError> {
    if let Some((_, message)) = output.and_then(trailing_separator_refusal) {
        return Err(PlanError::Message(message));
    }
    let name = input.display().to_string();
    let format = crate::inputs::input_format(input)?;
    let format = crate::refine::refined_format(input, format, csv, explicit_target(to, output))
        .map_err(PlanError::Core)?;
    let to = conversion_target(format, to, output)?;
    self_conversion_refusal(input, format, to)?;
    crate::inputs::reject_max_size_off_jpeg_image(format, to, image.max_bytes().is_some())?;
    crate::inputs::reject_svg_size_off_svg(format, image.svg_size().is_some())?;
    crate::inputs::reject_fail_on_loss_document(&name, format, to)?;
    crate::inputs::reject_stream_selection_off_video(format)?;
    if verify {
        check_verifiable(&name, format, to)?;
    }
    if sheet.is_some() {
        crate::fanout::check_selector(input, (format, Some(to)), crate::fanout::SELECTOR_FLAGS)?;
    }
    Ok(())
}

pub(super) fn judge(
    input: &Path,
    plan: &Result<BatchJob, PlanError>,
    aborted: Option<&str>,
    collision: Option<&str>,
    explicit_output: bool,
    if_exists: IfExists,
) -> PlannedInput {
    let verdict = verdict(input, plan, aborted, collision, explicit_output, if_exists);
    let existing_output = match plan {
        Ok(job) => is_file(&job.output),
        Err(PlanError::NeedsAddon(plan)) => is_file(&plan.output),
        _ => false,
    };
    PlannedInput {
        replaces: verdict.status == Verdict::WouldConvert && existing_output,
        ..verdict
    }
}

fn verdict(
    input: &Path,
    plan: &Result<BatchJob, PlanError>,
    aborted: Option<&str>,
    collision: Option<&str>,
    explicit_output: bool,
    if_exists: IfExists,
) -> PlannedInput {
    if let Some(message) = aborted {
        return refused(input, plan.as_ref().ok(), message.to_owned());
    }
    let job = match plan {
        Ok(job) => job,
        Err(PlanError::Message(message)) => {
            let own_prefix = format!("{}: ", input.display());
            let reason = message.strip_prefix(&own_prefix).unwrap_or(message);
            return refused(input, None, reason.to_owned());
        }
        Err(PlanError::Core(error)) => return refused(input, None, error.to_string()),
        Err(PlanError::NeedsAddon(plan)) => {
            return addon_verdict(input, plan, collision, explicit_output)
        }
    };
    let planned = |status, reason| PlannedInput {
        plan: None,
        warnings: Vec::new(),
        column_types: iqleb_cli::column_types::RequestedColumnTypes::new(
            job.format,
            &job.options.csv.column_types,
        ),
        input: path_text(input),
        inputs: None,
        part: planned_part(job),
        output: Some(path_text(&job.output)),
        to: Some(job.options.to.token()),
        status,
        replaces: false,
        reason,
        error: None,
    };
    if let Some(message) = collision {
        return refused(input, Some(job), message.to_owned());
    }
    if let Err(error) = crate::inputs::check_output_is_not_source(input, &job.output, job.format) {
        return refused(input, Some(job), error.to_string());
    }
    if if_exists == IfExists::Skip && iqleb_core::output_path_exists(&job.output) {
        return planned(Verdict::WouldSkip, Some("already exists"));
    }
    if let Some(message) = destination_refusal(input, &job.output, explicit_output, if_exists) {
        return refused(input, Some(job), message);
    }
    if let Some(error) = dialect_refusal(input, job) {
        return refused(input, Some(job), error.to_string());
    }
    if let Some(error) = selector_refusal(input, job) {
        return refused(input, Some(job), conversion_failure(&error));
    }
    if let Err(error) =
        crate::inputs::check_options_fit(input, &job.output, job.format, &job.options)
    {
        return refused(input, Some(job), conversion_failure(&error));
    }
    if job.format.family() == Family::Video {
        return video_verdict(input, job);
    }
    planned(Verdict::WouldConvert, None)
}

fn destination_refusal(
    input: &Path,
    output: &Path,
    explicit_output: bool,
    if_exists: IfExists,
) -> Option<String> {
    if let Err(error) = iqleb_core::validate_output_path(output) {
        return Some(conversion_failure(&error));
    }
    if let Err(error) = std::fs::metadata(input) {
        return Some(format!("Could not read '{}': {error}", input.display()));
    }
    if std::fs::symlink_metadata(output).is_ok_and(|metadata| !metadata.is_file()) {
        let error = IqlebError::WriteFailed {
            path: output.display().to_string(),
            detail: Detail::Ours(Box::new(Ours::OutputNotRegularFile)),
        };
        return Some(conversion_failure(&error));
    }
    if if_exists == IfExists::Refuse && is_file(output) {
        return Some(refusal(output));
    }
    if let Some((folder, error)) = explicit_output
        .then(|| {
            output
                .parent()
                .filter(|folder| !folder.as_os_str().is_empty())
        })
        .flatten()
        .and_then(|folder| Some((folder, unusable_folder(folder)?)))
    {
        let error = IqlebError::WriteFailed {
            path: folder.display().to_string(),
            detail: Detail::Ours(Box::new(Ours::OutputDirectoryReservationFailed {
                message: error.to_string(),
            })),
        };
        return Some(error.to_string());
    }
    unwritable_destination(output).map(|error| error.to_string())
}

fn addon_verdict(
    input: &Path,
    plan: &AddonPlan,
    collision: Option<&str>,
    explicit_output: bool,
) -> PlannedInput {
    let verdict = |status, reason| PlannedInput {
        output: Some(path_text(&plan.output)),
        to: Some(plan.route.output),
        status,
        reason,
        plan: Some(plan.label()),
        ..refused(input, None, String::new())
    };
    let same = || iqleb_core::check_addon_output(input, &plan.output).err();
    let refusal = collision
        .map(str::to_owned)
        .or_else(|| same().map(|error| conversion_failure(&error)));
    let skipped = plan.if_exists == IfExists::Skip && iqleb_core::output_path_exists(&plan.output);
    if refusal.is_none() && skipped {
        return PlannedInput {
            error: None,
            ..verdict(Verdict::WouldSkip, Some("already exists"))
        };
    }
    let refusal = refusal
        .or_else(|| destination_refusal(input, &plan.output, explicit_output, plan.if_exists))
        .or_else(|| plan.unavailable(input).map(|error| error.to_string()));
    PlannedInput {
        status: match refusal {
            Some(_) => Verdict::Refused,
            None => Verdict::WouldConvert,
        },
        error: refusal,
        ..verdict(Verdict::WouldConvert, None)
    }
}

fn video_verdict(input: &Path, job: &BatchJob) -> PlannedInput {
    let planned = |plan, warnings| PlannedInput {
        input: path_text(input),
        inputs: None,
        part: None,
        output: Some(path_text(&job.output)),
        to: Some(job.options.to.token()),
        status: Verdict::WouldConvert,
        replaces: false,
        reason: None,
        error: None,
        plan,
        warnings,
        column_types: None,
    };
    let Some(target) = Container::for_output(job.options.to) else {
        if job.options.to.family() != Family::Audio {
            return planned(None, Vec::new());
        }
        return match iqleb_core::check_video_to_audio(input, &job.output, &job.options) {
            Err(error) => refused(input, Some(job), conversion_failure(&error)),
            Ok(()) => planned(None, Vec::new()),
        };
    };
    let options = VideoOptions {
        fail_on_loss: job.options.fail_on_loss,
        selection: job.options.video,
        strip_metadata: job.options.image.strip_metadata(),
    };
    match iqleb_core::video::preview_remux(input, &job.output, target, &options, &SystemDiskSpace) {
        Err(error) => refused(input, Some(job), conversion_failure(&error)),
        Ok(VideoPreview {
            description: PlanDescription::Refuse(refusal),
            ..
        }) => {
            let error = IqlebError::from(VideoError::from(refusal));
            refused(input, Some(job), conversion_failure(&error))
        }
        Ok(preview) => planned(
            Some(preview.description.to_string()),
            preview.warnings.iter().map(ToString::to_string).collect(),
        ),
    }
}

fn dialect_refusal(input: &Path, job: &BatchJob) -> Option<IqlebError> {
    iqleb_cli::column_types::is_delimited_text(job.format)
        .then(|| iqleb_core::check_dialect(input, job.format, &job.options.csv).err())
        .flatten()
}

fn selector_refusal(input: &Path, job: &BatchJob) -> Option<IqlebError> {
    let selector = job.options.sheet.as_ref().filter(|_| !job.fanout)?;
    iqleb_core::check_listed_selector(input, job.format, selector).err()
}
