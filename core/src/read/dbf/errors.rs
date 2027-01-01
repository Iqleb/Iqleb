use std::path::Path;

use crate::{Detail, IqlebError};

pub(super) fn refuse(path: &Path, detail: impl ToString) -> IqlebError {
    IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name("a dBase table"),
        detail: Detail::read_refused(detail),
    }
}

pub(super) fn truncated(path: &Path, detail: impl std::fmt::Display) -> IqlebError {
    refuse(path, format!("the file is truncated or damaged: {detail}"))
}
