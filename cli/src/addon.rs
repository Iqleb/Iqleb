use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use iqleb_addons::{Enabled, Store, StoreError};
use iqleb_cli::TargetFormat;
use iqleb_core::{
    addon_input, addon_route, convert_with_addon, inspect_with_addon, resolve_addon, AddonCode,
    AddonFormat, AddonInspection, AddonJob, AddonRoute, ConvertReport, InputFormat, IqlebError,
    MissingAddon, OutputFormat, Progress, Provider, ADDON_FORMATS, ADDON_ROUTES,
};

use crate::batch::PlanError;
use crate::convert::CANCELLATION;
use crate::existing::{is_file, refusal, replaced_suffix, IfExists};
use crate::output::{diagnostic, display_path, display_text, JobResult};
use crate::single::{conversion_failure, explicit_target};

static TARGET: OnceLock<&'static AddonFormat> = OnceLock::new();
static UNUSABLE_OPTION: OnceLock<String> = OnceLock::new();
const USABLE_OPTIONS: [&str; 13] = [
    "input",
    "inputs",
    "output",
    "output_dir",
    "source_root",
    "to",
    "jobs",
    "quality",
    "fail_on_loss",
    "overwrite",
    "skip_existing",
    "json",
    "dry_run",
];

pub(crate) struct AddonPlan {
    pub(crate) addon: Enabled,
    pub(crate) route: &'static AddonRoute,
    pub(crate) output: PathBuf,
    quality: u8,
    pub(crate) if_exists: IfExists,
}

pub(crate) struct Wish<'a> {
    pub(crate) to: Option<TargetFormat>,
    pub(crate) output: Option<&'a Path>,
    pub(crate) output_dir: Option<&'a Path>,
    pub(crate) source_root: Option<&'a Path>,
    pub(crate) quality: u8,
    pub(crate) if_exists: IfExists,
}

pub(crate) fn set_target(target: &'static AddonFormat) {
    let _ = TARGET.set(target);
}

pub(crate) fn note_options(command: &clap::Command, options: &clap::ArgMatches) {
    let given = |argument: &&clap::Arg| {
        let id = argument.get_id().as_str();
        !USABLE_OPTIONS.contains(&id)
            && options.value_source(id) == Some(clap::parser::ValueSource::CommandLine)
    };
    let unusable = command.get_arguments().find(given);
    if let Some(name) = unusable.and_then(clap::Arg::get_long) {
        let _ = UNUSABLE_OPTION.set(format!("--{name}"));
    }
}

pub(crate) fn target() -> Option<&'static AddonFormat> {
    TARGET.get().copied()
}

fn extension(path: &Path) -> &str {
    path.extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("")
}

fn named_target(output: &Path) -> Option<&'static AddonFormat> {
    let named = extension(output);
    ADDON_FORMATS.iter().find(|format| {
        format
            .output_extension
            .is_some_and(|known| known.eq_ignore_ascii_case(named))
            && OutputFormat::from_extension(named).is_none()
    })
}

pub(crate) fn open_store_if_on() -> Result<Option<Store>, String> {
    let store = match Store::open_default() {
        Err(StoreError::NoFolder) => return Ok(None),
        store => store.map_err(|error| error.to_string())?,
    };
    if store.is_out_of_reach() {
        return Ok(None);
    }
    let on = store.is_on().map_err(|error| error.to_string())?;
    Ok(on.then_some(store))
}

pub(crate) fn plan(input: &Path, wish: &Wish<'_>) -> Option<Result<AddonPlan, PlanError>> {
    let source = addon_input(extension(input));
    let named = wish
        .output
        .filter(|_| wish.to.is_none())
        .and_then(named_target);
    let target = target().or(named);
    if crate::addon::target().is_some() {
        if let Some(error) = crate::inputs::missing_input(input) {
            return Some(Err(PlanError::Core(error)));
        }
    }
    if source.is_none() && target.is_none() || input.is_dir() || !input.exists() {
        return None;
    }
    let store = match open_store_if_on() {
        Ok(Some(store)) => store,
        Ok(None) if source.is_some() || crate::addon::target().is_none() => return None,
        Ok(None) => return target.map(|format| Err(PlanError::Core(missing(input, format)))),
        Err(message) => return Some(Err(PlanError::Message(message))),
    };
    Some(planned(input, wish, source, target, &store))
}

fn missing(input: &Path, format: &'static AddonFormat) -> IqlebError {
    MissingAddon {
        path: input.display().to_string(),
        format,
    }
    .into()
}

fn planned(
    input: &Path,
    wish: &Wish<'_>,
    source: Option<&'static AddonFormat>,
    target: Option<&'static AddonFormat>,
    store: &Store,
) -> Result<AddonPlan, PlanError> {
    crate::inputs::check_regular_input(input)?;
    let from = match source {
        Some(format) => format.token,
        None => {
            let format = crate::inputs::input_format(input)?;
            ADDON_ROUTES
                .iter()
                .map(|route| route.input)
                .find(|token| InputFormat::from_token(token) == Some(format))
                .unwrap_or(format.label())
        }
    };
    let asked = target
        .map(|format| format.token)
        .or_else(|| explicit_target(wish.to, wish.output).map(OutputFormat::extension));
    let route = match asked {
        Some(to) => addon_route(from, to),
        None if wish.output.is_some() => None,
        None => ADDON_ROUTES.iter().find(|route| route.input == from),
    };
    let route = route.ok_or_else(|| {
        let outputs: Vec<_> = ADDON_ROUTES
            .iter()
            .filter(|route| route.input == from)
            .map(|route| route.output)
            .collect();
        match outputs.is_empty() {
            true => format!("'{}': no add-on can convert {from}.", input.display()),
            false => format!(
                "'{}': an add-on can convert {from} only to {}.",
                input.display(),
                outputs.join(", ")
            ),
        }
    })?;
    refuse_unusable_option(input)?;
    let output = match wish.output {
        Some(output) => output.to_path_buf(),
        None => {
            let extension = iqleb_core::addon_format(route.output)
                .and_then(|format| format.output_extension)
                .unwrap_or(route.output);
            let beside = input.with_extension(extension);
            let folder = crate::inputs::destination_dir(input, wish.source_root, wish.output_dir)?;
            match (folder, beside.file_name()) {
                (Some(folder), Some(name)) => folder.join(name),
                _ => beside,
            }
        }
    };
    Ok(AddonPlan {
        addon: resolve_addon(store, route, input).map_err(PlanError::Core)?,
        route,
        output,
        quality: wish.quality,
        if_exists: wish.if_exists,
    })
}

fn refuse_unusable_option(input: &Path) -> Result<(), String> {
    match UNUSABLE_OPTION.get() {
        Some(option) => Err(format!(
            "'{}': {option} does not apply to a file an add-on reads.",
            input.display()
        )),
        None => Ok(()),
    }
}

impl AddonPlan {
    fn convert(
        &self,
        input: &Path,
        provider: &mut Provider,
        progress: impl FnMut(Progress),
    ) -> Result<ConvertReport, IqlebError> {
        let job = AddonJob {
            input,
            output: &self.output,
            quality: Some(self.quality),
            fail_on_loss: crate::convert::fail_on_loss(),
            on_existing: self.if_exists.on_existing(),
            cancellation: &CANCELLATION,
        };
        convert_with_addon(&self.addon, self.route, &job, provider, progress)
    }

    fn failed(&self, code: AddonCode, input: &Path, reason: String) -> IqlebError {
        IqlebError::Addon {
            code,
            path: input.display().to_string(),
            addon: self.addon.manifest.name_and_id(),
            reason,
        }
    }

    pub(crate) fn unavailable(&self, input: &Path) -> Option<IqlebError> {
        iqleb_core::addons_unavailable()
            .map(|reason| self.failed(AddonCode::SandboxUnavailable, input, reason))
    }

    fn confirm(&self, input: &Path) -> Result<(), IqlebError> {
        let changed = |reason| self.failed(AddonCode::Changed, input, reason);
        let store = Store::open_default().map_err(|error| changed(error.to_string()))?;
        let now = resolve_addon(&store, self.route, input)?;
        let same = now.folder == self.addon.folder
            && now.fingerprint == self.addon.fingerprint
            && now.program == self.addon.program;
        match same {
            true => Ok(()),
            false => Err(changed(
                "another add-on or version was enabled in the meantime".to_string(),
            )),
        }
    }

    pub(crate) fn label(&self) -> String {
        let manifest = &self.addon.manifest;
        format!("add-on: {} {}", manifest.name_and_id(), manifest.version)
    }

    fn is_skipped(&self) -> bool {
        self.if_exists == IfExists::Skip && iqleb_core::output_path_exists(&self.output)
    }

    fn is_refused(&self, input: &Path) -> bool {
        self.if_exists == IfExists::Refuse
            && is_file(&self.output)
            && std::fs::metadata(input).is_ok()
            && iqleb_core::check_addon_output(input, &self.output).is_ok()
    }

    fn announcement(&self) -> String {
        let manifest = &self.addon.manifest;
        let program = self.addon.program.as_deref().map(display_path);
        format!(
            "Using the add-on {} {}{}.",
            manifest.name_and_id(),
            manifest.version,
            program.map_or_else(String::new, |path| format!(", which runs {path}"))
        )
    }
}

pub(crate) fn announce<'a>(plans: impl Iterator<Item = &'a AddonPlan>) {
    let lines: std::collections::BTreeSet<_> = plans
        .filter(|plan| {
            !plan.is_skipped() && !(plan.if_exists == IfExists::Refuse && is_file(&plan.output))
        })
        .map(AddonPlan::announcement)
        .collect();
    for line in lines {
        diagnostic(format_args!("{}", display_text(&line)));
    }
}

pub(crate) enum Told {
    Out(String),
    Diagnostic(String),
}

pub(crate) fn run(
    plan: &AddonPlan,
    input: &Path,
    tell: &mut dyn FnMut(Told),
    progress: impl FnMut(Progress),
) -> JobResult {
    let skipped = |tell: &mut dyn FnMut(Told)| {
        tell(Told::Out(format!(
            "{} → {} (skipped: already exists)",
            display_path(input),
            display_path(&plan.output)
        )));
        JobResult::skipped(input, &plan.output)
    };
    let occupied = |existing: &Path, tell: &mut dyn FnMut(Told)| {
        tell(Told::Diagnostic(refusal(existing)));
        JobResult::occupied(input, &plan.output, existing)
    };
    if plan.is_skipped() {
        return skipped(tell);
    }
    if plan.is_refused(input) {
        return occupied(&plan.output, tell);
    }
    let mut provider = Provider::of(&plan.addon);
    let converted = catch_unwind(AssertUnwindSafe(|| {
        iqleb_core::watch_replaced(&plan.output, || {
            plan.confirm(input)?;
            plan.convert(input, &mut provider, progress)
        })
    }));
    let Ok((converted, replaced)) = converted else {
        let message = format!(
            "{}: internal error while converting this file",
            display_path(input)
        );
        tell(Told::Diagnostic(message.clone()));
        return JobResult::failed(input, Some(&plan.output), message).with_provider(provider);
    };
    match converted {
        Ok(report) => {
            tell(Told::Out(format!(
                "{} → {} ({}){}",
                display_path(input),
                display_path(&plan.output),
                plan.label(),
                replaced_suffix(replaced)
            )));
            for line in crate::output::report_advisories(&report, Some(input)) {
                tell(Told::Diagnostic(line));
            }
            JobResult::converted_by_addon(input, &plan.output, report).with_replaced(replaced)
        }
        Err(error) if plan.if_exists == IfExists::Skip && error.is_destination_occupied() => {
            skipped(tell)
        }
        Err(error) => {
            if let Some(existing) = plan.if_exists.refused_path(&error) {
                return occupied(existing, tell).with_provider(provider);
            }
            tell(Told::Diagnostic(conversion_failure(&error)));
            JobResult::failed_core(input, Some(&plan.output), &error).with_replaced(replaced)
        }
    }
    .with_provider(provider)
}

pub(crate) fn inspect(input: &Path) -> Option<Result<AddonInspection, String>> {
    let source = addon_input(extension(input)).filter(|_| input.is_file())?;
    let store = match open_store_if_on() {
        Ok(store) => store?,
        Err(message) => return Some(Err(message)),
    };
    if let Err(message) = refuse_unusable_option(input) {
        return Some(Err(message));
    }
    let mut refusal = missing(input, source);
    for route in ADDON_ROUTES
        .iter()
        .filter(|route| route.input == source.token)
    {
        match resolve_addon(&store, route, input) {
            Ok(addon) => {
                let answers = addon.manifest.used_routes().any(|(declared, known)| {
                    declared.inspect && known.input == route.input && known.output == route.output
                });
                if answers {
                    crate::convert::cancel_on_interrupt();
                    return Some(
                        inspect_with_addon(&addon, route, input, &CANCELLATION)
                            .map_err(|error| error.to_string()),
                    );
                }
            }
            Err(IqlebError::MissingAddon(_)) => {}
            Err(error) => refusal = error,
        }
    }
    Some(Err(refusal.to_string()))
}

pub(crate) fn may_convert(inputs: &[PathBuf]) -> bool {
    let known = |input: &PathBuf| addon_input(extension(input)).is_some() && input.is_file();
    (target().is_some() || inputs.iter().any(known)) && matches!(open_store_if_on(), Ok(Some(_)))
}

pub(crate) fn refuse_other_than_files(
    inputs: &[PathBuf],
    piped: bool,
    combine: bool,
    fans_out: bool,
) -> Result<(), String> {
    if (piped || combine || fans_out) && (target().is_some() || may_convert(inputs)) {
        return Err("An add-on converts one named file into one named file. It does not work with standard input or output, --combine or 'all'.".to_string());
    }
    Ok(())
}
