use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use iqleb_core::{Compression, InputFormat, IqlebError};

static SHOWN: Mutex<Vec<(PathBuf, PathBuf)>> = Mutex::new(Vec::new());

pub(crate) fn source_of(input: &Path) -> PathBuf {
    SHOWN
        .lock()
        .ok()
        .and_then(|pairs| {
            pairs
                .iter()
                .find(|(alias, _)| alias == input)
                .map(|(_, original)| original.clone())
        })
        .unwrap_or_else(|| input.to_path_buf())
}

pub(crate) fn check_output_is_not_source(
    input: &Path,
    output: &Path,
    format: InputFormat,
) -> Result<(), IqlebError> {
    let source = source_of(input);
    iqleb_core::check_output_is_not_input(&source, output, format)?;
    if super::protected::is_same_file(&source, output) {
        return Err(IqlebError::OutputIsInput {
            path: source.display().to_string(),
        });
    }
    super::check_output_is_not_schema_file(output)
}

pub(crate) fn shown(text: &str) -> Cow<'_, str> {
    let Ok(pairs) = SHOWN.lock() else {
        return Cow::Borrowed(text);
    };
    if pairs.is_empty() {
        return Cow::Borrowed(text);
    }
    let mut text = text.to_string();
    for (alias, original) in pairs.iter() {
        let (alias, original) = (alias.display().to_string(), original.display().to_string());
        text = text.replace(&alias, &original);
        let escaped = |raw: &str| {
            let quoted = serde_json::to_string(raw).unwrap_or_default();
            quoted.trim_matches('"').to_string()
        };
        text = text.replace(&escaped(&alias), &escaped(&original));
    }
    Cow::Owned(text)
}

pub(crate) struct TokenAliases {
    _dir: tempfile::TempDir,
}

pub(crate) fn alias_inputs(
    inputs: Vec<PathBuf>,
    token: &str,
    has_destination: bool,
) -> Result<(Vec<PathBuf>, TokenAliases), String> {
    if !has_destination {
        return Err(format!(
            "--from {token} reads each file as {token} whatever its extension, so the outputs cannot go beside the inputs; name them with -o or --output-dir."
        ));
    }
    if let Some(input) = inputs
        .iter()
        .find(|input| Compression::from_path(input).is_compressed())
    {
        return Err(format!(
            "--from {token} does not apply to '{}', which has a compression suffix; extract it first.",
            input.display()
        ));
    }
    let mut dir = tempfile::Builder::new();
    dir.prefix("iqleb-tables-");
    #[cfg(unix)]
    dir.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
    let dir = dir.tempdir().map_err(|error| error.to_string())?;
    let mut aliases = Vec::with_capacity(inputs.len());
    for (at, input) in inputs.iter().enumerate() {
        crate::inputs::check_regular_input(input)?;
        let folder = dir.path().join(at.to_string());
        std::fs::create_dir(&folder).map_err(|error| error.to_string())?;
        let alias = folder.join(format!("page.{token}"));
        link_or_copy(input, &alias)
            .map_err(|error| format!("could not read '{}': {error}", input.display()))?;
        if let Ok(mut pairs) = SHOWN.lock() {
            pairs.push((alias.clone(), input.clone()));
        }
        aliases.push(alias);
    }
    Ok((aliases, TokenAliases { _dir: dir }))
}

fn link_or_copy(input: &Path, alias: &Path) -> std::io::Result<()> {
    let absolute = std::fs::canonicalize(input)?;
    if std::fs::hard_link(&absolute, alias).is_ok() {
        return Ok(());
    }
    #[cfg(unix)]
    if std::os::unix::fs::symlink(&absolute, alias).is_ok() {
        return Ok(());
    }
    std::fs::copy(&absolute, alias).map(drop)
}
