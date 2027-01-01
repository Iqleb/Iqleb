use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::path::{Component, Path, PathBuf};

use glob::{MatchOptions, Pattern};
use iqleb_core::{Compression, InputFormat, COMPOUND_INPUT_EXTENSIONS};

use super::walk::Walk;

#[derive(Clone, Copy)]
pub(super) struct Limits {
    pub(super) walked: usize,
    pub(super) matched: usize,
}

pub(super) const LIMITS: Limits = Limits {
    walked: 1_000_000,
    matched: 250_000,
};

pub(crate) fn expand_inputs(args: Vec<PathBuf>) -> Result<Vec<PathBuf>, String> {
    expand_inputs_within(args, LIMITS)
}

pub(crate) fn expand_inputs_outside(
    args: Vec<PathBuf>,
    output_dir: Option<&Path>,
) -> Result<Vec<PathBuf>, String> {
    expand_leaving_out(args, LIMITS, output_dir)
}

pub(super) fn expand_inputs_within(
    args: Vec<PathBuf>,
    limits: Limits,
) -> Result<Vec<PathBuf>, String> {
    expand_leaving_out(args, limits, None)
}

fn expand_leaving_out(
    args: Vec<PathBuf>,
    limits: Limits,
    output_dir: Option<&Path>,
) -> Result<Vec<PathBuf>, String> {
    let lone = args.len() == 1;
    let mut seen = HashSet::new();
    let mut inputs = Vec::new();
    for arg in args {
        let typed = arg
            .to_str()
            .filter(|s| s[prefix_len(s)..].contains(WILDCARDS) && !arg.exists());
        let expanded = match typed {
            Some(typed) => {
                let spelled = verbatim_separators(typed);
                let folder = literal_folder(&spelled);
                let escaped = format!("{}{}", escape_folder(folder), &spelled[folder.len()..]);
                let pattern = escaped.as_str();
                let invalid = |e: glob::PatternError| format!("Invalid pattern '{typed}': {e}");
                let walk = Walk::new(pattern, SHELL_MATCH.case_sensitive, limits.walked)
                    .map_err(invalid)?;
                let shell = Pattern::new(&named_components(Path::new(pattern))).map_err(invalid)?;
                let spelled_parents = parent_dirs(Path::new(pattern));
                let mut matches: Vec<PathBuf> = Vec::new();
                for path in walk {
                    let path = path.map_err(|_| {
                        format!(
                            "'{typed}' reaches more than {} folders and files; name a narrower folder.",
                            limits.walked
                        )
                    })?;
                    if (path.is_file()
                        || super::source::is_bundle_dir(&path)
                        || is_dangling_link(&path))
                        && parent_dirs(&path) <= spelled_parents
                        && shell.matches_with(&named_components(&path), SHELL_MATCH)
                    {
                        if matches.len() == limits.matched {
                            return Err(format!(
                                "'{typed}' matches more than {} files; split it into narrower patterns.",
                                limits.matched
                            ));
                        }
                        matches.push(path);
                    }
                }
                if matches.is_empty() {
                    return Err(format!("No files match '{typed}'."));
                }
                match output_dir.filter(|dir| strictly_inside(dir, folder)) {
                    Some(dir) => {
                        let found = matches.len();
                        let kept = super::mirror::without_generated(matches, dir);
                        if kept.is_empty() {
                            return Err(super::mirror::nothing_outside(dir));
                        }
                        if kept.len() < found {
                            eprintln!(
                                "Left out {} file(s) already inside --output-dir '{}'.",
                                found - kept.len(),
                                dir.display()
                            );
                        }
                        kept
                    }
                    None => matches,
                }
            }
            None if lone && arg.is_dir() && !super::source::is_bundle_dir(&arg) => {
                let folder = arg.display();
                let base = arg.to_string_lossy();
                let base = escape_folder(base.trim_end_matches(std::path::is_separator));
                let extension = suggested_extension(&arg);
                return Err(format!(
                    "'{folder}' is a directory; pass its files or a glob such as '{base}/*.{extension}'."
                ));
            }
            None => vec![arg],
        };
        for path in expanded {
            if seen.insert(input_key(&path)) {
                inputs.push(path);
            }
        }
    }
    Ok(inputs)
}

const WILDCARDS: [char; 3] = ['*', '?', '['];

fn prefix_len(path: &str) -> usize {
    match Path::new(path).components().next() {
        Some(Component::Prefix(prefix)) => prefix.as_os_str().len(),
        _ => 0,
    }
}

fn verbatim_separators(path: &str) -> Cow<'_, str> {
    match Path::new(path).components().next() {
        Some(Component::Prefix(prefix)) if prefix.kind().is_verbatim() => {
            path.replace('/', "\\").into()
        }
        _ => path.into(),
    }
}

fn escape_folder(folder: &str) -> String {
    let (prefix, rest) = folder.split_at(prefix_len(folder));
    format!("{prefix}{}", Pattern::escape(rest))
}

fn literal_folder(pattern: &str) -> &str {
    let mut end = prefix_len(pattern);
    for part in pattern[end..].split_inclusive(std::path::is_separator) {
        let next = end + part.len();
        let literal = part.ends_with(std::path::is_separator)
            && (!part.contains(WILDCARDS) || Path::new(&pattern[..next]).is_dir());
        if !literal {
            break;
        }
        end = next;
    }
    &pattern[..end]
}

fn strictly_inside(output_dir: &Path, folder: &str) -> bool {
    let base = identity_of(Path::new(if folder.is_empty() { "." } else { folder }));
    let output = identity_of(output_dir);
    output != base && output.starts_with(base)
}

pub(super) const FOLDER_LISTING_LIMIT: usize = 10_000;

fn suggested_extension(folder: &Path) -> String {
    let mut counts = BTreeMap::new();
    for entry in std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .take(FOLDER_LISTING_LIMIT)
        .flatten()
    {
        if let Some(extension) = readable_extension(&entry) {
            let key = if SHELL_MATCH.case_sensitive {
                extension
            } else {
                extension.to_lowercase()
            };
            *counts.entry(key).or_insert(0usize) += 1;
        }
    }
    counts
        .into_iter()
        .max_by_key(|(extension, count)| (*count, std::cmp::Reverse(extension.clone())))
        .map_or_else(|| "csv".to_string(), |(extension, _)| extension)
}

fn readable_extension(entry: &std::fs::DirEntry) -> Option<String> {
    let name = entry.file_name();
    let name = name.to_str().filter(|name| !name.starts_with('.'))?;
    let path = Path::new(name);
    let ft = entry.file_type().ok()?;
    let format = InputFormat::from_path(path).ok()?;
    if !(ft.is_file() || (ft.is_dir() && format.is_bundle_directory())) {
        return None;
    }
    let last = path.extension()?.to_str()?;
    if let Some(compound) = COMPOUND_INPUT_EXTENSIONS
        .iter()
        .find(|compound| name.to_ascii_lowercase().ends_with(&format!(".{compound}")))
    {
        Some((*compound).to_string())
    } else if Compression::from_path(path).is_compressed() {
        let inner = Path::new(path.file_stem()?).extension()?.to_str()?;
        Some(format!("{inner}.{last}"))
    } else {
        Some(last.to_string())
    }
}

fn is_dangling_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok() && !path.exists()
}

const SHELL_MATCH: MatchOptions = MatchOptions {
    case_sensitive: cfg!(not(windows)),
    require_literal_separator: true,
    require_literal_leading_dot: true,
};

pub(super) fn named_components(path: &Path) -> String {
    path.components()
        .filter(|c| matches!(c, Component::Normal(_) | Component::ParentDir))
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn parent_dirs(path: &Path) -> usize {
    path.components()
        .filter(|c| matches!(c, Component::ParentDir))
        .count()
}

fn input_key(path: &Path) -> PathBuf {
    let is_link = std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_symlink());
    if let (true, Some(name)) = (is_link, path.file_name()) {
        let parent = path.parent().filter(|p| !p.as_os_str().is_empty());
        if let Ok(directory) = std::fs::canonicalize(parent.unwrap_or(Path::new("."))) {
            return directory.join(name);
        }
    }
    identity_of(path)
}

pub(super) fn identity_of(path: &Path) -> PathBuf {
    std::fs::canonicalize(path)
        .or_else(|_| std::path::absolute(path))
        .unwrap_or_else(|_| path.to_path_buf())
}
