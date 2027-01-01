use super::os_failure::{
    ends_with_out_of_descriptors, in_house_text, is_out_of_descriptors_text, system_failure,
};
use super::{IqlebError, RejectedCell};
use crate::detail::{Detail, Ours};

impl IqlebError {
    pub(crate) fn io(path: &std::path::Path, source: std::io::Error) -> Self {
        IqlebError::Io {
            path: path.display().to_string(),
            source,
        }
    }

    pub(crate) fn with_path(mut self, from: &std::path::Path, to: &std::path::Path) -> Self {
        let from = from.display().to_string();
        if let Self::Io { path, .. }
        | Self::InvalidData { path, .. }
        | Self::EmptyInput { path, .. }
        | Self::NeedsMemory { path, .. }
        | Self::DecompressionBomb { path, .. }
        | Self::Cancelled { path, .. }
        | Self::ReadFailed { path, .. } = &mut self
        {
            if *path == from {
                *path = to.display().to_string();
            }
        }
        self
    }

    pub(crate) fn read_detail(path: &std::path::Path, detail: Detail) -> Self {
        IqlebError::ReadFailed {
            path: path.display().to_string(),
            detail,
        }
    }

    pub(crate) fn read(path: &std::path::Path, detail: impl ToString) -> Self {
        let text = detail.to_string();
        let detail = if ends_with_out_of_descriptors(&text) {
            Detail::ours(Ours::InputOpenFileLimit { message: text })
        } else {
            Detail::foreign(text)
        };
        Self::read_detail(path, detail)
    }

    pub(crate) fn write_foreign(path: &std::path::Path, detail: impl ToString) -> Self {
        let text = detail.to_string();
        let detail = if is_out_of_descriptors_text(&text) {
            Detail::ours(Ours::OutputOpenFileLimit { message: text })
        } else {
            Detail::foreign(text)
        };
        IqlebError::WriteFailed {
            path: path.display().to_string(),
            detail,
        }
    }

    pub(crate) fn write_output_refused(path: &std::path::Path, message: &str) -> Self {
        IqlebError::WriteFailed {
            path: path.display().to_string(),
            detail: Detail::output_refused(message),
        }
    }

    pub(crate) fn write_image_refused(path: &std::path::Path, message: &str) -> Self {
        IqlebError::WriteFailed {
            path: path.display().to_string(),
            detail: Detail::image_refused(message),
        }
    }

    pub(crate) fn write_error(
        path: &std::path::Path,
        error: impl std::error::Error + 'static,
    ) -> Self {
        if let Some(text) = in_house_text(&error) {
            return Self::write_ours(path, Ours::OutputRefused { message: text });
        }
        match system_failure(&error) {
            Some(system) => Self::write_foreign(path, system),
            None => Self::write_foreign(path, error),
        }
    }

    pub fn temp_unusable(what: &str, cause: impl ToString) -> Self {
        let folder = std::env::temp_dir();
        let cause = cause.to_string();
        let mut message = format!(
            "couldn't write {what} in the temporary directory {}: {cause}",
            folder.display()
        );
        if ends_with_out_of_descriptors(&cause) {
            return Self::write_ours(&folder, Ours::OutputOpenFileLimit { message });
        }
        message.push_str(
            ". Free space there, make it writable, or point TMPDIR (TMP on Windows) at \
             another folder, then try again.",
        );
        Self::write_ours(&folder, Ours::OutputRefused { message })
    }

    pub fn is_destination_occupied(&self) -> bool {
        matches!(
            self,
            IqlebError::WriteFailed { detail: Detail::Foreign(text), .. }
                if *text == std::io::Error::from(std::io::ErrorKind::AlreadyExists).to_string()
        )
    }

    pub(crate) fn write_ours(path: &std::path::Path, detail: Ours) -> Self {
        IqlebError::WriteFailed {
            path: path.display().to_string(),
            detail: Detail::ours(detail),
        }
    }

    pub(crate) fn rejected_cells(&self) -> &[RejectedCell] {
        match self {
            IqlebError::ValueOutOfRange { rejected, .. } => rejected,
            _ => &[],
        }
    }

    pub(crate) fn rejected_line(&self) -> Option<u64> {
        let IqlebError::ValueOutOfRange { detail, .. } = self else {
            return None;
        };
        let message = match detail {
            Detail::Foreign(message) => message,
            Detail::Ours(ours) => match &**ours {
                Ours::CsvParseRefused { message } => message,
                _ => return None,
            },
            _ => return None,
        };
        let (_, rest) = message.rsplit_once(" at line ")?;
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        rest[..digits].parse().ok()
    }

    pub(crate) fn recoverable_columns(&self) -> Vec<String> {
        match self {
            IqlebError::ValueOutOfRange { column, also, .. } => {
                std::iter::once(column).chain(also).cloned().collect()
            }
            _ => Vec::new(),
        }
    }
}
