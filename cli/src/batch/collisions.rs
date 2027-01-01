use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use iqleb_core::{FanoutPart, InputFormat, SheetSelector};

use super::{BatchJob, PlanError};

// What the probe answers for when the destination directory cannot be written
// or read. Refusing a batch that would have been fine is recoverable; merging
// two conversions into one file is not.
pub(crate) const ASSUMED_MERGES_CASE: bool = cfg!(any(windows, target_os = "macos"));

pub(crate) fn check_output_collisions(
    planned: &[(PathBuf, Result<BatchJob, PlanError>)],
    mut merges_case: impl FnMut(&Path) -> bool,
) -> Result<(), String> {
    let mut source_exact = HashMap::new();
    let mut source_folded = HashMap::new();
    #[cfg(windows)]
    let mut source_file_ids = HashMap::new();
    let mut directories = HashMap::new();
    for (input, _) in planned {
        let (directory, name) = output_identity(&crate::inputs::source_of(input), &mut directories);
        source_exact.insert(directory.join(&name), input.as_path());
        source_folded.insert(directory.join(folded_name(&name)), input.as_path());
        #[cfg(windows)]
        if let Some(file_id) = existing_file_identity(input) {
            source_file_ids.insert(file_id, input.as_path());
        }
    }
    let mut exact: HashMap<PathBuf, Taken> = HashMap::new();
    let mut folded: HashMap<PathBuf, Taken> = HashMap::new();
    #[cfg(windows)]
    let mut output_file_ids = HashMap::new();
    for (input, plan) in planned {
        let (output, sheet, selector, fanout) = match plan {
            Ok(job) => (
                &job.output,
                sheet_name(job),
                selector_flag(job.format),
                job.fanout,
            ),
            Err(PlanError::NeedsAddon(plan)) => (&plan.output, None, "", false),
            Err(_) => continue,
        };
        crate::inputs::check_output_is_not_schema_file(output)
            .map_err(|error| error.to_string())?;
        let (directory, name) = output_identity(output, &mut directories);
        let exact_key = directory.join(&name);
        let folded_key = directory.join(folded_name(&name));
        let source = source_exact.get(&exact_key).or_else(|| {
            source_folded
                .get(&folded_key)
                .filter(|_| merges_case(&directory))
        });
        if let Some(source) = source {
            return Err(format!(
                "'{}' would write '{}' and would overwrite selected input '{}'. Choose a different output directory.",
                input.display(),
                output.display(),
                source.display()
            ));
        }
        #[cfg(windows)]
        if let Some(file_id) = existing_file_identity(output) {
            if let Some(source) = source_file_ids.get(&file_id) {
                return Err(format!(
                    "'{}' would write '{}' and would overwrite selected input '{}'. Choose a different output directory.",
                    input.display(),
                    output.display(),
                    source.display()
                ));
            }
        }
        let entry = Taken {
            input: input.as_path(),
            output,
            sheet,
            selector,
            fanout,
        };
        if let Some(first) = exact.insert(exact_key, entry) {
            return Err(collision(first, entry, ""));
        }
        #[cfg(windows)]
        if let Some(file_id) = existing_file_identity(output) {
            if let Some(first) = output_file_ids.insert(file_id, entry) {
                return Err(collision(first, entry, ""));
            }
        }
        if let Some(first) = folded.insert(folded_key, entry) {
            if merges_case(&directory) {
                let note = format!(
                    " — this directory treats '{}' as the same name",
                    output.display()
                );
                return Err(collision(first, entry, &note));
            }
        }
    }
    Ok(())
}

#[cfg(windows)]
fn existing_file_identity(path: &Path) -> Option<same_file::Handle> {
    same_file::Handle::from_path(path).ok()
}

fn folded_name(name: &OsStr) -> OsString {
    name.to_str().map_or_else(
        || name.to_os_string(),
        |text| {
            text.chars()
                .map(simple_lowercase)
                .collect::<String>()
                .into()
        },
    )
}

fn simple_lowercase(c: char) -> char {
    let mut lower = c.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(single), None) => single,
        _ => c,
    }
}

fn output_identity(
    output: &Path,
    directories: &mut HashMap<PathBuf, PathBuf>,
) -> (PathBuf, OsString) {
    let absolute = std::path::absolute(output).unwrap_or_else(|_| output.to_path_buf());
    let fallback_name = absolute
        .file_name()
        .unwrap_or_else(|| absolute.as_os_str())
        .to_os_string();
    let absent = std::fs::symlink_metadata(&absolute)
        .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound);
    let resolved = (!absent)
        .then(|| std::fs::canonicalize(&absolute).ok())
        .flatten()
        .unwrap_or_else(|| {
            let directory = absolute.parent().unwrap_or(Path::new("")).to_path_buf();
            directories
                .entry(directory.clone())
                .or_insert_with(|| resolve_existing_prefix(&directory))
                .join(&fallback_name)
        });
    let resolved = iqleb_core::output_identity(&resolved);
    let name = resolved
        .file_name()
        .unwrap_or_else(|| resolved.as_os_str())
        .to_os_string();
    let directory = resolved.parent().unwrap_or(Path::new("")).to_path_buf();
    (directory, name)
}

fn resolve_existing_prefix(directory: &Path) -> PathBuf {
    directory
        .ancestors()
        .find_map(|ancestor| {
            let resolved = std::fs::canonicalize(ancestor).ok()?;
            Some(resolved.join(directory.strip_prefix(ancestor).ok()?))
        })
        .unwrap_or_else(|| directory.to_path_buf())
}

// Whether this directory gives two spellings that differ only by case the same
// file. Probe it rather than the OS: Windows and default macOS merge case,
// typical Linux does not, and either can be configured the other way. The
// probe's own name carries upper case so that its lower-cased spelling is a
// different string, which is what makes the lookup mean anything.
pub(super) fn directory_merges_case(directory: &Path) -> bool {
    let Ok(probe) = tempfile::Builder::new()
        .prefix("IQLEB-case-probe-")
        .suffix(".iqleb-tmp")
        .tempfile_in(directory)
    else {
        return ASSUMED_MERGES_CASE;
    };
    let Some(name) = probe.path().file_name() else {
        return ASSUMED_MERGES_CASE;
    };
    directory
        .join(name.to_ascii_lowercase())
        .try_exists()
        .unwrap_or(ASSUMED_MERGES_CASE)
}

#[derive(Clone, Copy)]
struct Taken<'a> {
    input: &'a Path,
    output: &'a Path,
    sheet: Option<&'a str>,
    selector: &'static str,
    fanout: bool,
}

pub(super) fn sheet_name(job: &BatchJob) -> Option<&str> {
    match &job.options.sheet {
        Some(SheetSelector::Name(name)) => Some(name),
        _ => None,
    }
}

fn selector_flag(format: InputFormat) -> &'static str {
    match FanoutPart::for_format(format) {
        FanoutPart::Table => "--table",
        FanoutPart::Message => "--message",
        FanoutPart::Member => "--page",
        _ => "--sheet",
    }
}

fn collision(first: Taken, second: Taken, note: &str) -> String {
    match (first.sheet, second.sheet) {
        (Some(a), Some(b)) if first.input == second.input => format!(
            "'{a}' and '{b}' in '{}' would both write '{}'{note}. Convert them one at a time with {} and -o.",
            second.input.display(),
            first.output.display(),
            second.selector
        ),
        _ => format!(
            "'{}' and '{}' would both write '{}'{note}. Convert one of them on its own with {}another folder (--output-dir).",
            first.input.display(),
            second.input.display(),
            first.output.display(),
            if second.fanout { "" } else { "another name (-o) or " }
        ),
    }
}
