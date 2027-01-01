use std::path::Path;

use iqleb_core::{InputFormat, IqlebError, OnExisting};

pub(crate) const OUTPUT_EXISTS: &str = "output-exists";
pub(crate) const SET_NOT_WRITTEN: &str = "not written: another slide image of this deck already exists (--keep-partial writes the slides whose names are free)";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum IfExists {
    Refuse,
    Skip,
    Replace,
}

impl IfExists {
    pub(crate) fn from_flags(overwrite: bool, skip_existing: bool) -> Self {
        match (overwrite, skip_existing) {
            (true, _) => Self::Replace,
            (_, true) => Self::Skip,
            _ => Self::Refuse,
        }
    }

    pub(crate) fn on_existing(self) -> OnExisting {
        match self {
            Self::Refuse => OnExisting::Refuse,
            Self::Skip => OnExisting::Preserve,
            Self::Replace => OnExisting::Replace,
        }
    }

    pub(crate) fn refuses(self, input: &Path, output: &Path, format: InputFormat) -> bool {
        self == Self::Refuse
            && is_file(output)
            && std::fs::metadata(input).is_ok()
            && crate::inputs::check_output_is_not_source(input, output, format).is_ok()
    }

    pub(crate) fn refused_path(self, error: &IqlebError) -> Option<&Path> {
        match error {
            IqlebError::WriteFailed { path, .. }
                if self == Self::Refuse && error.is_destination_occupied() =>
            {
                Some(Path::new(path))
            }
            _ => None,
        }
    }
}

pub(crate) fn is_file(output: &Path) -> bool {
    std::fs::symlink_metadata(output).is_ok_and(|metadata| metadata.is_file())
}

pub(crate) fn refusal(existing: &Path) -> String {
    format!(
        "'{}' already exists and was not replaced. Pass --overwrite to replace it, --skip-existing to keep it and skip this conversion, or -o to choose another name (--output-dir for several files).",
        existing.display()
    )
}

pub(crate) fn replaced_suffix(replaced: bool) -> &'static str {
    if replaced {
        ", replaced the existing file"
    } else {
        ""
    }
}
