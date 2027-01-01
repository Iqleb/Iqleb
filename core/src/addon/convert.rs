use std::fs::OpenOptions;
use std::io::Error;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use iqleb_addon_runner::{
    Event, Failure, Finished, Job, Limits, Note as AddonNote, Program, Request, Sandbox, Stream,
    SystemSandbox, Task,
};
use iqleb_addons::{Enabled, Refusal, Store, StoreError};
use serde::Serialize;
use serde_json::Map;

use super::check::check;
use super::Provider;
use crate::cancel::{self, ConversionCancellation};
use crate::convert::resources::memory_share;
use crate::convert::{
    output_len, preflight_output_directory, resolves_to_same_file, validate_output_path,
    ConvertReport, OnExisting, TempOutput,
};
use crate::error::AddonCode;
use crate::format::{addon_format, addon_input, AddonRoute, Family};
use crate::note::{refuse_loss, split_notes, Note, NoteDetail, NoteKind};
use crate::progress::Progress;
use crate::{IqlebError, MissingAddon};

const IMAGE_TIME: Duration = Duration::from_secs(2 * 60);
const MEDIA_TIME: Duration = Duration::from_secs(30 * 60);
const MAX_IMAGE_BYTES: u64 = 4 << 30;
const MAX_ADDON_MEMORY: usize = 4 << 30;

pub struct AddonJob<'a> {
    pub input: &'a Path,
    pub output: &'a Path,
    pub quality: Option<u8>,
    pub fail_on_loss: bool,
    pub on_existing: OnExisting,
    pub cancellation: &'a ConversionCancellation,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonInspection {
    pub schema_version: u32,
    pub provider: Provider,
    pub container: String,
    pub streams: Vec<Stream>,
    pub notes: Vec<String>,
}

pub fn resolve_addon(
    store: &Store,
    route: &'static AddonRoute,
    input: &Path,
) -> Result<Enabled, IqlebError> {
    let failed = |code, addon: String, reason: &str| IqlebError::Addon {
        code,
        path: input.display().to_string(),
        addon,
        reason: reason.to_string(),
    };
    store.resolve(route).map_err(|refusal| match refusal {
        Refusal::Missing => missing(route, input),
        Refusal::Disabled(id) => failed(AddonCode::Disabled, id, "it is not enabled"),
        Refusal::Changed(id) => failed(
            AddonCode::Changed,
            id,
            "its files are not the ones you enabled",
        ),
        Refusal::Incompatible(id) => failed(
            AddonCode::Incompatible,
            id,
            "it does not work with this version of Iqleb on this computer",
        ),
        Refusal::Several(ids) => failed(
            AddonCode::Refused("several"),
            ids.join(", "),
            "more than one enabled add-on converts this; choose one of them ('iqleb addons prefer' on the command line)",
        ),
        Refusal::Store(error) => store_failure(error),
    })
}

fn store_failure(error: StoreError) -> IqlebError {
    match error {
        StoreError::Io { path, reason } => IqlebError::io(&path, Error::other(reason)),
        other => IqlebError::io(Path::new("add-ons"), Error::other(other.to_string())),
    }
}

fn missing(route: &AddonRoute, input: &Path) -> IqlebError {
    let format = input
        .extension()
        .and_then(|extension| addon_input(extension.to_str()?))
        .or_else(|| addon_format(route.output))
        .or_else(|| addon_format(route.input));
    match format {
        Some(format) => IqlebError::MissingAddon(MissingAddon {
            path: input.display().to_string(),
            format,
        }),
        None => unreachable!("every add-on route names an add-on format"),
    }
}

pub(super) struct Attempt<'a> {
    pub(super) addon: &'a Enabled,
    pub(super) route: &'static AddonRoute,
    pub(super) input: &'a Path,
    pub(super) cancelled: &'a dyn Fn() -> bool,
    pub(super) sandbox: &'a dyn Sandbox,
    pub(super) limits: Limits,
}

impl Attempt<'_> {
    fn failed(&self, code: AddonCode, reason: impl ToString) -> IqlebError {
        IqlebError::Addon {
            code,
            path: self.input.display().to_string(),
            addon: self.addon.manifest.name_and_id(),
            reason: reason.to_string(),
        }
    }

    pub(super) fn run(
        &self,
        task: Task,
        folder: &Path,
        quality: Option<u8>,
        provider: &mut Provider,
        mut on_event: impl FnMut(Event),
    ) -> Result<Finished, IqlebError> {
        let program = Program::confirm(
            self.addon,
            self.limits.memory,
            folder,
            self.sandbox,
            self.cancelled,
        )
        .map_err(|failure| self.explain(failure))?;
        if let Some(program) = &program {
            provider.confirm(program);
        }
        let extension = addon_format(self.route.output)
            .and_then(|format| format.output_extension)
            .unwrap_or(self.route.output);
        let mut options = Map::new();
        let declared = self.addon.manifest.used_routes().any(|(route, known)| {
            (known.input, known.output) == (self.route.input, self.route.output)
                && route.options.iter().any(|name| name == "quality")
        });
        if let Some(quality) =
            quality.filter(|_| declared && self.route.options.contains(&"quality"))
        {
            options.insert("quality".to_string(), quality.into());
        }
        let job = Job {
            addon: self.addon,
            task,
            request: Request {
                input: self.input,
                input_format: self.route.input,
                output_format: self.route.output,
                output_name: &format!("output.{extension}"),
                options,
            },
            limits: self.limits.clone(),
            staging_parent: folder,
            program: program.as_ref(),
        };
        job.run(self.sandbox, self.cancelled, &mut on_event)
            .map_err(|failure| self.explain(failure))
    }

    fn explain(&self, failure: Failure) -> IqlebError {
        let (code, reason) = match failure {
            Failure::Cancelled => return cancel::cancelled(self.input, cancel::TRANSFORM),
            Failure::Addon { note, .. } => {
                let reason = note.text.unwrap_or_else(|| refusal(note.code).to_string());
                return self.failed(AddonCode::Refused(note.code), reason);
            }
            Failure::Core { code, reason, .. } => (code, reason),
        };
        let code = match code {
            "read-failed" => return IqlebError::io(self.input, Error::other(reason)),
            "write-failed" => {
                return IqlebError::write_error(self.input, Error::other(reason));
            }
            "addon-incompatible" => AddonCode::Incompatible,
            "addon-timeout" => AddonCode::Timeout,
            "addon-protocol" => AddonCode::Protocol,
            "addon-output-rejected" => AddonCode::OutputRejected,
            "program-missing" => AddonCode::ProgramMissing,
            "sandbox-unavailable" => AddonCode::SandboxUnavailable,
            _ => AddonCode::Crashed,
        };
        self.failed(code, reason)
    }
}

fn refusal(code: &str) -> &'static str {
    match code {
        "invalid-data" => "the file is damaged",
        "unsupported-content" => "it cannot convert this kind of content",
        "needs-memory" => "it needs more memory than it may use",
        "limit-exceeded" => "the file is over a limit of the add-on",
        "program-missing-feature" => "the program it uses lacks a needed feature",
        _ => "it reported a failure of its own",
    }
}

pub(super) fn limits(family: Family, folder: &Path) -> Limits {
    let (time, most) = match family {
        Family::Image => (IMAGE_TIME, MAX_IMAGE_BYTES),
        _ => (MEDIA_TIME, crate::audio::MAX_OUTPUT_BYTES),
    };
    let free = crate::archive::available_space(folder).unwrap_or(most);
    let memory = memory_share().min(MAX_ADDON_MEMORY) as u64;
    Limits::new(time, memory, most.min(free))
}

fn addon_note(name: &str, note: AddonNote) -> Note {
    let told = note.text.unwrap_or_else(|| note.code.replace('-', " "));
    let kind = if note.code == "other" {
        NoteKind::AddonNote
    } else {
        NoteKind::AddonLoss
    };
    Note::new(
        format!("{name}: {told}"),
        NoteDetail {
            key: Some(note.code.to_string()),
            ..NoteDetail::new(kind)
        },
    )
}

pub(super) fn about_output(reason: &str, file: &Path) -> String {
    iqleb_addons::clean(&reason.replace(&format!("'{}'", file.display()), "its output"))
}

fn folder_of(path: &Path) -> PathBuf {
    path.parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf()
}

pub fn addons_unavailable() -> Option<String> {
    SystemSandbox.unavailable()
}

pub fn check_addon_output(input: &Path, output: &Path) -> Result<(), IqlebError> {
    validate_output_path(output)?;
    if resolves_to_same_file(input, output) {
        return Err(IqlebError::OutputIsInput {
            path: input.display().to_string(),
        });
    }
    Ok(())
}

pub fn convert_with_addon(
    addon: &Enabled,
    route: &'static AddonRoute,
    job: &AddonJob<'_>,
    provider: &mut Provider,
    mut progress: impl FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    check_addon_output(job.input, job.output)?;
    crate::read::refuse_empty_file(job.input)?;
    preflight_output_directory(job.output)?;
    let total_bytes = output_len(job.input)?;
    let folder = folder_of(job.output);
    let attempt = Attempt {
        addon,
        route,
        input: job.input,
        cancelled: &|| job.cancellation.is_cancelled(),
        sandbox: &SystemSandbox,
        limits: limits(route.family, &folder),
    };
    let mut told = |fraction: f64| {
        progress(Progress {
            rows: 0,
            bytes_read: Some((fraction * total_bytes as f64) as u64),
            total_bytes,
            total_rows: None,
        });
    };
    told(0.0);
    let mut notes = Vec::new();
    let finished = attempt.run(
        Task::Convert,
        &folder,
        job.quality,
        provider,
        |event| match event {
            Event::Ready => {}
            Event::Progress(fraction) => told(fraction),
            Event::Note(note) => notes.push(addon_note(&addon.manifest.name_and_id(), note)),
        },
    )?;
    let Finished::Converted(staging) = finished else {
        return Err(attempt.failed(AddonCode::Protocol, "it answered another question"));
    };
    if job.fail_on_loss {
        refuse_loss(&notes, job.output)?;
    }

    let temp = TempOutput::reserve(job.output)
        .map_err(|error| IqlebError::write_error(job.output, error))?;
    let copy = || {
        let mut copy = OpenOptions::new().write(true).open(temp.path())?;
        std::io::copy(&mut std::fs::File::open(staging.output())?, &mut copy)
    };
    copy().map_err(|error| IqlebError::write_foreign(job.output, error))?;
    drop(staging);
    let time = attempt.limits.job;
    let started = Instant::now();
    let stop = || job.cancellation.is_cancelled() || started.elapsed() > time;
    let checked = check(temp.path(), route.validator, &stop);
    job.cancellation.checkpoint(job.output, cancel::VERIFY)?;
    checked.map_err(|reason| {
        attempt.failed(
            AddonCode::OutputRejected,
            about_output(&reason, temp.path()),
        )
    })?;
    temp.commit_with(job.output, job.on_existing)?;
    told(1.0);

    let (notes, note_details) = split_notes(notes);
    Ok(ConvertReport {
        sheets: Vec::new(),
        rows: 0,
        input_bytes: total_bytes,
        output_bytes: output_len(job.output)?,
        notes,
        note_details,
        document: None,
        verification: None,
        image: None,
    })
}

pub fn inspect_with_addon(
    addon: &Enabled,
    route: &'static AddonRoute,
    input: &Path,
    cancellation: &ConversionCancellation,
) -> Result<AddonInspection, IqlebError> {
    crate::read::refuse_empty_file(input)?;
    let folder = std::env::temp_dir();
    let attempt = Attempt {
        addon,
        route,
        input,
        cancelled: &|| cancellation.is_cancelled(),
        sandbox: &SystemSandbox,
        limits: limits(route.family, &folder),
    };
    let mut notes = Vec::new();
    let mut provider = Provider::of(addon);
    let finished = attempt.run(Task::Inspect, &folder, None, &mut provider, |event| {
        if let Event::Note(note) = event {
            notes.push(addon_note(&addon.manifest.name_and_id(), note).text);
        }
    })?;
    match finished {
        Finished::Inspected { container, streams } => Ok(AddonInspection {
            schema_version: 1,
            provider,
            container,
            streams,
            notes,
        }),
        Finished::Converted(_) => {
            Err(attempt.failed(AddonCode::Protocol, "it answered another question"))
        }
    }
}
