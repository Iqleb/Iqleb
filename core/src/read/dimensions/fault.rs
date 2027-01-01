use std::io::ErrorKind;
use std::path::Path;

use zip::result::ZipError;

use crate::read::excel::damaged_package;
use crate::{Detail, IqlebError};

#[derive(Clone, Debug)]
pub(crate) enum PartFault {
    Damaged(String),
    Refused(String),
    Rejected(String),
    Over(String),
}

impl PartFault {
    pub(super) fn of_zip(name: &str, error: &ZipError) -> Self {
        match error {
            ZipError::InvalidArchive(_) | ZipError::UnsupportedArchive(_) => {
                Self::Damaged(format!("{name}: {error}"))
            }
            ZipError::Io(io) => Self::of_read(name, io),
            _ => Self::Refused(format!("{name}: {error}")),
        }
    }

    pub(super) fn of_read(name: &str, error: &std::io::Error) -> Self {
        let damaged = error.raw_os_error().is_none()
            && matches!(
                error.kind(),
                ErrorKind::InvalidData | ErrorKind::InvalidInput | ErrorKind::UnexpectedEof
            );
        let cause = format!("{name}: {error}");
        if damaged {
            Self::Damaged(cause)
        } else {
            Self::Refused(cause)
        }
    }

    pub(crate) fn into_error(self, path: &Path) -> IqlebError {
        match self {
            Self::Damaged(_) => damaged_package(path),
            other => other.into_read_error(path),
        }
    }

    pub(super) fn into_read_error(self, path: &Path) -> IqlebError {
        match self {
            Self::Damaged(cause) | Self::Refused(cause) => IqlebError::read(path, cause),
            Self::Rejected(detail) => IqlebError::read_ours(path, detail, Detail::read_refused),
            Self::Over(detail) => IqlebError::read_ours(path, detail, Detail::workbook_over_limit),
        }
    }
}
