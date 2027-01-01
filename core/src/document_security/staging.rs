use std::fs::File;
use std::path::{Path, PathBuf};

use super::{SafetyCode, SafetyError};

const STAGING_PREFIX: &str = "iqleb-document-";
const MAX_LEAF_NAME_BYTES: usize = 128;

pub(crate) struct PrivateStaging {
    directory: tempfile::TempDir,
}

impl PrivateStaging {
    pub(crate) fn new() -> std::io::Result<Self> {
        let mut builder = tempfile::Builder::new();
        builder.prefix(STAGING_PREFIX);
        owner_only_directory(&mut builder);
        let directory = builder.tempdir()?;
        owner_only_directory_mode(directory.path())?;
        Ok(Self { directory })
    }

    pub(crate) fn path(&self) -> &Path {
        self.directory.path()
    }

    pub(crate) fn output_path(&self, leaf: &str) -> Result<PathBuf, SafetyError> {
        validate_leaf(leaf)?;
        Ok(self.directory.path().join(leaf))
    }

    pub(crate) fn create_output(&self, leaf: &str) -> Result<File, SafetyError> {
        let output = self.output_path(leaf)?;
        crate::claim::create_owner_only(&output).map_err(|error| {
            SafetyError::new(SafetyCode::Io, "document-staging", error.to_string())
        })
    }
}

#[cfg(unix)]
fn owner_only_directory(builder: &mut tempfile::Builder<'_, '_>) {
    use std::os::unix::fs::PermissionsExt;
    builder.permissions(std::fs::Permissions::from_mode(0o700));
}

#[cfg(unix)]
fn owner_only_directory_mode(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
}

#[cfg(not(unix))]
fn owner_only_directory_mode(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(not(unix))]
fn owner_only_directory(_builder: &mut tempfile::Builder<'_, '_>) {}

fn validate_leaf(leaf: &str) -> Result<(), SafetyError> {
    let allowed = !leaf.is_empty()
        && leaf.len() <= MAX_LEAF_NAME_BYTES
        && leaf != "."
        && leaf != ".."
        && leaf
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'));

    if allowed {
        Ok(())
    } else {
        Err(SafetyError::target(
            SafetyCode::UnsafePath,
            "document-staging",
            leaf,
            "staged file names must be short allowlisted leaf names",
        ))
    }
}

#[cfg(all(test, unix))]
mod mode_tests;

#[cfg(test)]
mod tests;
