use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

use iqleb_core::{Detail, FanoutPart, InputFormat, IqlebError, OutputFormat};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) struct AppError {
    pub(crate) kind: String,
    pub(crate) message: String,
    pub(crate) fields: BTreeMap<String, String>,
}

macro_rules! app_error_kinds {
    ($($variant:ident => $kind:literal,)+) => {
        #[allow(dead_code)]
        pub(crate) enum AppErrorKind {
            $($variant,)+
        }

        impl AppErrorKind {
            #[cfg(feature = "ts-export")]
            pub(crate) const ALL: &'static [&'static str] = &[$($kind),+];

            pub(crate) fn as_str(&self) -> &'static str {
                match self {
                    $(AppErrorKind::$variant => $kind,)+
                }
            }
        }
    };
}

app_error_kinds! {
    Internal => "internal",
    AppFileFailed => "app-file-failed",
    AppFileLocked => "app-file-locked",
    OpenFailed => "open-failed",
    RevealFailed => "reveal-failed",
    FanoutTruncated => "fanout-truncated",
    FanoutOverCeiling => "fanout-over-ceiling",
    NonUnicodeName => "non-unicode-name",
    InputIsFolder => "input-is-folder",
    OutputReservationFailed => "output-reservation-failed",
    OutputNameExhausted => "output-name-exhausted",
    OutsideSourceFolder => "outside-source-folder",
    OutsideOutputFolder => "outside-output-folder",
    InsideOutputFolder => "inside-output-folder",
    SlideRolledBack => "slide-rolled-back",
    MemberRolledBack => "member-rolled-back",
    InvalidDelimiter => "invalid-delimiter",
    InvalidDialectMarker => "invalid-dialect-marker",
    InvalidFixedWidths => "invalid-fixed-widths",
    InvalidImageQuality => "invalid-image-quality",
    InvalidPngPreset => "invalid-png-preset",
    InvalidSvgSize => "invalid-svg-size",
    InvalidOperation => "invalid-operation",
    OperationInProgress => "operation-in-progress",
    ConversionRunning => "conversion-running",
    Forbidden => "forbidden",
    OutputMissing => "output-missing",
    SourceMissing => "source-missing",
    NoFileManager => "no-file-manager",
    NoApplication => "no-application",
    NotYetSupported => "not-yet-supported",
    OutputFolderMissing => "output-folder-missing",
    OutputFolderNotAFolder => "output-folder-not-a-folder",
    OutputFolderReadOnly => "output-folder-read-only",
    WorkbookPathTooLong => "workbook-path-too-long",
}

impl AppError {
    pub(crate) fn new(
        kind: AppErrorKind,
        message: impl Into<String>,
        fields: impl IntoIterator<Item = (&'static str, String)>,
    ) -> Self {
        AppError {
            kind: kind.as_str().to_string(),
            message: message.into(),
            fields: fields
                .into_iter()
                .map(|(name, value)| (name.to_string(), value))
                .collect(),
        }
    }
}

impl From<IqlebError> for AppError {
    fn from(err: IqlebError) -> Self {
        AppError {
            kind: err.kind().to_string(),
            message: err.to_string(),
            fields: err
                .fields()
                .into_iter()
                .map(|(name, value)| (name.to_string(), value))
                .collect(),
        }
    }
}

pub(crate) fn internal_error(detail: impl ToString) -> AppError {
    let detail = detail.to_string();
    AppError::new(AppErrorKind::Internal, detail.clone(), [("detail", detail)])
}

pub(crate) fn system_error(kind: AppErrorKind, path: &Path, reason: impl ToString) -> AppError {
    let reason = reason.to_string();
    AppError::new(
        kind,
        reason.clone(),
        [
            ("path", path.display().to_string()),
            ("detail", reason),
            ("detailTag", "foreign".to_string()),
        ],
    )
}

pub(crate) fn ensure_nonempty(path: &Path, len: usize) -> Result<(), AppError> {
    if len == 0 {
        return Err(AppError::from(IqlebError::EmptyInput {
            path: path.display().to_string(),
            detail: Detail::None,
        }));
    }
    Ok(())
}

pub(crate) fn ensure_has_sheets(path: &Path, len: usize) -> Result<(), AppError> {
    if len == 0 {
        let word = match InputFormat::from_path(path) {
            Ok(InputFormat::Sqlite | InputFormat::Icalendar) => "tables",
            _ => "sheets",
        };
        return Err(AppError {
            kind: "empty-input".to_string(),
            message: format!("'{}' has no {word}.", path.display()),
            fields: BTreeMap::from([
                ("path".to_string(), path.display().to_string()),
                ("detail".to_string(), String::new()),
            ]),
        });
    }
    Ok(())
}

pub(crate) fn ensure_fanout_within_ceiling(path: &Path, count: usize) -> Result<(), AppError> {
    let part = InputFormat::from_path(path)
        .map(FanoutPart::for_format)
        .unwrap_or(FanoutPart::Sheet);
    iqleb_core::check_fanout_size(count, part).map_err(|refusal| {
        AppError::new(
            AppErrorKind::FanoutOverCeiling,
            format!(
                "'{}' has {count} {} — more than the {} outputs one run writes. Convert one {} instead; nothing was converted.",
                path.display(),
                part.plural(),
                refusal.ceiling,
                part.tag()
            ),
            [
                ("path", path.display().to_string()),
                ("count", count.to_string()),
                ("ceiling", refusal.ceiling.to_string()),
                ("unit", part.tag().to_string()),
            ],
        )
    })
}

pub(crate) fn ensure_fanout_bytes_within_ceiling(
    path: &Path,
    count: usize,
    to: OutputFormat,
) -> Result<(), AppError> {
    let part = InputFormat::from_path(path)
        .map(FanoutPart::for_format)
        .unwrap_or(FanoutPart::Frame);
    iqleb_core::check_fanout_bytes(path, to)
        .map_err(AppError::from)?
        .map_err(|refusal| {
            AppError::new(
                AppErrorKind::FanoutOverCeiling,
                iqleb_core::fanout_bytes_message(path, count, part, &refusal),
                [
                    ("path", path.display().to_string()),
                    ("count", count.to_string()),
                    ("ceiling", refusal.ceiling.to_string()),
                    ("bytes", refusal.bytes.to_string()),
                    ("unit", "bytes".to_string()),
                ],
            )
        })
}

pub(crate) fn fanout_truncated(dir: &Path, total: usize, cap: usize) -> AppError {
    let message = format!(
        "The folder '{}' contains {total} supported files — at most {cap} can \
         be converted at once. Split the folder or select fewer files; \
         nothing was converted.",
        dir.display()
    );
    AppError::new(
        AppErrorKind::FanoutTruncated,
        message,
        [
            ("dir", dir.display().to_string()),
            ("total", total.to_string()),
            ("cap", cap.to_string()),
        ],
    )
}

#[cfg(test)]
mod tests;
