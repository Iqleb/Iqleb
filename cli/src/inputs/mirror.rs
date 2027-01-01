use std::path::{Path, PathBuf};

use super::expand::identity_of;

static TYPED_SOURCE_ROOT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

pub(crate) fn mirror_root(root: &Path) -> Result<PathBuf, String> {
    let _ = TYPED_SOURCE_ROOT.set(root.to_path_buf());
    std::fs::canonicalize(root)
        .ok()
        .filter(|resolved| resolved.is_dir())
        .ok_or_else(|| format!("--source-root '{}' is not a folder.", root.display()))
}

pub(crate) fn mirrored_dir(
    input: &Path,
    root: &Path,
    output_dir: &Path,
) -> Result<PathBuf, String> {
    let resolved = std::fs::canonicalize(super::source_of(input))
        .map_err(|error| format!("'{}': {error}", input.display()))?;
    iqleb_core::mirrored_output_dir(&resolved, root, output_dir).ok_or_else(|| {
        format!(
            "'{}' is outside --source-root '{}'; convert each root in its own run.",
            input.display(),
            TYPED_SOURCE_ROOT
                .get()
                .map_or(root, PathBuf::as_path)
                .display()
        )
    })
}

pub(crate) fn destination_dir(
    input: &Path,
    source_root: Option<&Path>,
    output_dir: Option<&Path>,
) -> Result<Option<PathBuf>, String> {
    match (source_root, output_dir) {
        (Some(root), Some(dir)) => mirrored_dir(input, root, dir).map(Some),
        _ => Ok(output_dir.map(Path::to_path_buf)),
    }
}

pub(crate) fn without_generated(inputs: Vec<PathBuf>, output_dir: &Path) -> Vec<PathBuf> {
    let output_root = identity_of(output_dir);
    inputs
        .into_iter()
        .filter(|input| !identity_of(input).starts_with(&output_root))
        .collect()
}

pub(crate) fn nothing_outside(output_dir: &Path) -> String {
    format!(
        "Every selected file is inside --output-dir '{}'; nothing to convert.",
        output_dir.display()
    )
}

pub(crate) fn exclude_generated(
    inputs: Vec<PathBuf>,
    output_dir: &Path,
) -> Result<Vec<PathBuf>, String> {
    let kept = without_generated(inputs, output_dir);
    if kept.is_empty() {
        return Err(nothing_outside(output_dir));
    }
    Ok(kept)
}
