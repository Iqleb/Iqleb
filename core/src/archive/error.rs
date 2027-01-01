use std::fmt;

use thiserror::Error;

use crate::read::dimensions::group_digits;
use crate::read::guard::human_bytes;
use crate::IqlebError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameProblem {
    Empty,
    TooLong { bytes: usize, limit: usize },
    Nul,
    Absolute,
    DriveLetter,
    ParentComponent,
    Duplicate,
}

impl NameProblem {
    pub fn kind(self) -> &'static str {
        match self {
            Self::Empty => "archive-name-empty",
            Self::TooLong { .. } => "archive-name-length",
            Self::Nul => "archive-name-nul",
            Self::Absolute => "archive-name-absolute",
            Self::DriveLetter => "archive-name-drive",
            Self::ParentComponent => "archive-name-parent",
            Self::Duplicate => "archive-name-duplicate",
        }
    }

    fn reason(self) -> String {
        match self {
            Self::Empty => "has an entry with an empty name".to_string(),
            Self::TooLong { bytes, limit } => format!(
                "has an entry name of {} bytes, above the {} Iqleb accepts",
                group_digits(bytes as u64),
                group_digits(limit as u64)
            ),
            Self::Nul => "has an entry name that contains a NUL byte".to_string(),
            Self::Absolute => "has an entry with an absolute path".to_string(),
            Self::DriveLetter => "has an entry name that starts with a drive letter".to_string(),
            Self::ParentComponent => "has an entry name with a '..' component".to_string(),
            Self::Duplicate => "holds two entries with the same name".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    Name {
        path: String,
        entry: String,
        problem: NameProblem,
    },
    EncryptedEntry {
        path: String,
        entry: String,
    },
    EncryptedHeaders {
        path: String,
    },
    MultiVolume {
        path: String,
    },
    SelfExtracting {
        path: String,
    },
    CabinetSpan {
        path: String,
        missing: String,
    },
    EntryCount {
        path: String,
        limit: u64,
    },
    TotalBytes {
        path: String,
        bytes: u64,
        limit: u64,
    },
    EntryBytes {
        path: String,
        entry: String,
        bytes: u64,
        ceiling: u64,
    },
    SizeMismatch {
        path: String,
        entry: String,
        declared: u64,
        actual: u64,
    },
    HardlinkBytes {
        path: String,
        entry: String,
        bytes: u64,
        limit: u64,
    },
    HardlinkTarget {
        path: String,
        entry: String,
    },
    SymlinkUnsupported {
        output: String,
        format: &'static str,
        entry: String,
    },
    Memory {
        path: String,
        bytes: usize,
        budget: usize,
    },
    DiskSpace {
        output: String,
        bytes: u64,
        available: u64,
    },
    SameFormat {
        output: String,
        format: &'static str,
    },
    LevelUnsupported {
        output: String,
        format: &'static str,
    },
    LevelRange {
        output: String,
        level: u32,
        min: u32,
        max: u32,
    },
    FidelityLoss {
        output: String,
        kinds: String,
    },
    SingleEntryOnly {
        path: String,
        output: String,
        format: &'static str,
    },
    NotRegularFile {
        path: String,
        output: String,
        format: &'static str,
        entry: String,
    },
    NoEntries {
        path: String,
        output: String,
        format: &'static str,
    },
}

impl Refusal {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Name { problem, .. } => problem.kind(),
            Self::EncryptedEntry { .. } => "archive-encrypted",
            Self::EncryptedHeaders { .. } => "archive-encrypted-headers",
            Self::MultiVolume { .. } => "archive-multi-volume",
            Self::SelfExtracting { .. } => "archive-self-extracting",
            Self::CabinetSpan { .. } => "archive-cab-span",
            Self::EntryCount { .. } => "archive-entry-limit",
            Self::TotalBytes { .. } => "archive-total-limit",
            Self::EntryBytes { .. } => "archive-entry-ratio",
            Self::SizeMismatch { .. } => "archive-size-mismatch",
            Self::HardlinkBytes { .. } => "archive-hardlink-limit",
            Self::HardlinkTarget { .. } => "archive-hardlink-target",
            Self::SymlinkUnsupported { .. } => "archive-symlink-unsupported",
            Self::Memory { .. } => "archive-needs-memory",
            Self::DiskSpace { .. } => "archive-disk-space",
            Self::SameFormat { .. } => "archive-same-format",
            Self::LevelUnsupported { .. } => "archive-level-unsupported",
            Self::LevelRange { .. } => "archive-level-range",
            Self::FidelityLoss { .. } => "archive-fidelity-loss",
            Self::SingleEntryOnly { .. } => "archive-single-entry",
            Self::NotRegularFile { .. } => "archive-not-regular-file",
            Self::NoEntries { .. } => "archive-no-entries",
        }
    }
}

impl Refusal {
    pub fn params(&self) -> Vec<(&'static str, String)> {
        let text = |name, value: &str| (name, value.to_owned());
        let number = |name, value: u64| (name, value.to_string());
        let size = |name, value: u64| (name, human_bytes(value));
        match self {
            Self::Name {
                path,
                entry,
                problem,
            } => {
                let mut params = vec![text("path", path), text("entry", entry)];
                if let NameProblem::TooLong { bytes, limit } = problem {
                    params.push(number("bytes", *bytes as u64));
                    params.push(number("limit", *limit as u64));
                }
                params
            }
            Self::EncryptedEntry { path, entry } | Self::HardlinkTarget { path, entry } => {
                vec![text("path", path), text("entry", entry)]
            }
            Self::EncryptedHeaders { path }
            | Self::MultiVolume { path }
            | Self::CabinetSpan { path, .. }
            | Self::SelfExtracting { path } => vec![text("path", path)],
            Self::EntryCount { path, limit } => vec![text("path", path), number("limit", *limit)],
            Self::TotalBytes { path, bytes, limit } => vec![
                text("path", path),
                size("size", *bytes),
                size("limit", *limit),
            ],
            Self::EntryBytes {
                path,
                entry,
                bytes,
                ceiling,
            } => vec![
                text("path", path),
                text("entry", entry),
                size("size", *bytes),
                size("ceiling", *ceiling),
            ],
            Self::SizeMismatch {
                path,
                entry,
                declared,
                actual,
            } => vec![
                text("path", path),
                text("entry", entry),
                number("declared", *declared),
                number("actual", *actual),
            ],
            Self::HardlinkBytes {
                path,
                entry,
                bytes,
                limit,
            } => vec![
                text("path", path),
                text("entry", entry),
                size("size", *bytes),
                size("limit", *limit),
            ],
            Self::SymlinkUnsupported {
                output,
                format,
                entry,
            } => vec![
                text("output", output),
                text("format", format),
                text("entry", entry),
            ],
            Self::Memory {
                path,
                bytes,
                budget,
            } => vec![
                text("path", path),
                size("size", *bytes as u64),
                size("limit", *budget as u64),
            ],
            Self::DiskSpace {
                output,
                bytes,
                available,
            } => vec![
                text("output", output),
                size("size", *bytes),
                size("available", *available),
            ],
            Self::SameFormat { output, format } | Self::LevelUnsupported { output, format } => {
                vec![text("output", output), text("format", format)]
            }
            Self::LevelRange {
                output,
                level,
                min,
                max,
            } => vec![
                text("output", output),
                number("level", u64::from(*level)),
                number("min", u64::from(*min)),
                number("max", u64::from(*max)),
            ],
            Self::FidelityLoss { output, kinds } => {
                vec![text("output", output), text("kinds", kinds)]
            }
            Self::SingleEntryOnly {
                path,
                output,
                format,
            }
            | Self::NoEntries {
                path,
                output,
                format,
            } => vec![
                text("path", path),
                text("output", output),
                text("format", format),
            ],
            Self::NotRegularFile {
                path,
                output,
                format,
                entry,
            } => vec![
                text("path", path),
                text("output", output),
                text("format", format),
                text("entry", entry),
            ],
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name {
                path,
                entry,
                problem,
            } => write!(
                f,
                "'{path}' {} ('{entry}'), so Iqleb refuses the whole archive.",
                problem.reason()
            ),
            Self::EncryptedEntry { path, entry } => write!(
                f,
                "'{path}' has an encrypted entry ('{entry}'). Iqleb does not handle passwords; decrypt the archive with the tool that made it, then convert it."
            ),
            Self::EncryptedHeaders { path } => write!(
                f,
                "'{path}' encrypts its list of entries. Iqleb does not handle passwords; decrypt the archive with the tool that made it, then convert it."
            ),
            Self::MultiVolume { path } => write!(
                f,
                "'{path}' is one part of a split or multi-volume archive. Join the parts into one archive with the tool that made them, then convert it."
            ),
            Self::SelfExtracting { path } => write!(
                f,
                "'{path}' is a self-extracting program, not a plain archive. Iqleb does not convert executables."
            ),
            Self::CabinetSpan { path, missing } => write!(
                f,
                "'{path}' is one part of a spanned cabinet set and needs {missing}. Iqleb reads one cabinet at a time; join the set into a single cabinet with the tool that made it, then convert it."
            ),
            Self::EntryCount { path, limit } => write!(
                f,
                "'{path}' holds more than {} entries, the most Iqleb converts in one archive.",
                group_digits(*limit)
            ),
            Self::TotalBytes { path, bytes, limit } => write!(
                f,
                "'{path}' unpacks to at least {}, above the {} Iqleb converts in one archive.",
                human_bytes(*bytes),
                human_bytes(*limit)
            ),
            Self::EntryBytes {
                path,
                entry,
                bytes,
                ceiling,
            } => write!(
                f,
                "'{path}' has an entry ('{entry}') that unpacks to {}, above the {} its compressed size allows.",
                human_bytes(*bytes),
                human_bytes(*ceiling)
            ),
            Self::SizeMismatch {
                path,
                entry,
                declared,
                actual,
            } => write!(
                f,
                "'{path}' is damaged: the entry '{entry}' declares {} bytes but holds {}.",
                group_digits(*declared),
                if actual > declared {
                    format!("more than {}", group_digits(*declared))
                } else {
                    group_digits(*actual)
                }
            ),
            Self::HardlinkBytes {
                path,
                entry,
                bytes,
                limit,
            } => write!(
                f,
                "'{path}' has a hard link ('{entry}') to {}, above the {} Iqleb copies for one link.",
                human_bytes(*bytes),
                human_bytes(*limit)
            ),
            Self::HardlinkTarget { path, entry } => write!(
                f,
                "'{path}' has a hard link ('{entry}') that does not point to an earlier file in the archive."
            ),
            Self::SymlinkUnsupported {
                output,
                format,
                entry,
            } => write!(
                f,
                "Cannot write '{output}': {format} cannot hold the symbolic link '{entry}', and Iqleb never follows links. Choose a format that holds links."
            ),
            Self::Memory {
                path,
                bytes,
                budget,
            } => write!(
                f,
                "Converting '{path}' needs about {} of working memory, above the {} this run may use. Free memory or raise IQLEB_MEMORY_BUDGET_MB, then try again.",
                human_bytes(*bytes as u64),
                human_bytes(*budget as u64)
            ),
            Self::DiskSpace {
                output,
                bytes,
                available,
            } => write!(
                f,
                "Cannot write '{output}': it needs about {} and its drive has {} free. Free some space or choose another folder.",
                human_bytes(*bytes),
                human_bytes(*available)
            ),
            Self::SameFormat { output, format } => write!(
                f,
                "Cannot write '{output}': it would be the same {format} archive again. Set a compression level to repack it."
            ),
            Self::LevelUnsupported { output, format } => write!(
                f,
                "Cannot write '{output}': {format} has no compression level. Remove the level, or choose a format that has one."
            ),
            Self::LevelRange {
                output,
                level,
                min,
                max,
            } => write!(
                f,
                "Cannot write '{output}': compression level {level} is outside the {min} to {max} its format accepts."
            ),
            Self::FidelityLoss { output, kinds } => write!(
                f,
                "Refusing to write '{output}': the conversion would lose fidelity ({kinds}). Nothing was written to that path."
            ),
            Self::SingleEntryOnly {
                path,
                output,
                format,
            } => write!(
                f,
                "Cannot write '{output}': a {format} file holds one file and '{path}' holds more than one entry. Convert it to tar.gz to keep all of them in one compressed file."
            ),
            Self::NotRegularFile {
                path,
                output,
                format,
                entry,
            } => write!(
                f,
                "Cannot write '{output}': a {format} file holds one regular file, and the entry '{entry}' in '{path}' is a folder, link or special file."
            ),
            Self::NoEntries {
                path,
                output,
                format,
            } => write!(
                f,
                "Cannot write '{output}': '{path}' holds no file to convert, and a {format} file holds exactly one file."
            ),
        }
    }
}

impl std::error::Error for Refusal {}

#[derive(Debug, Error)]
pub enum ArchiveError {
    #[error("{0}")]
    Refused(#[from] Refusal),
    #[error(transparent)]
    Engine(#[from] IqlebError),
}

impl From<ArchiveError> for IqlebError {
    fn from(error: ArchiveError) -> Self {
        match error {
            ArchiveError::Engine(error) => error,
            ArchiveError::Refused(Refusal::FidelityLoss { output, kinds }) => {
                let kinds = kinds
                    .split(", ")
                    .map(|code| {
                        code.split('-')
                            .enumerate()
                            .map(|(index, word)| match index {
                                0 => word.to_string(),
                                _ => word[..1].to_uppercase() + &word[1..],
                            })
                            .collect::<String>()
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                IqlebError::FidelityLoss {
                    output,
                    kinds,
                    advice: String::new(),
                }
            }
            ArchiveError::Refused(refusal) => IqlebError::ArchiveRefused {
                refusal: refusal.kind(),
                message: refusal.to_string(),
                params: refusal.params(),
            },
        }
    }
}

impl ArchiveError {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Refused(refusal) => refusal.kind(),
            Self::Engine(error) => error.kind(),
        }
    }
}

#[derive(Debug, Error)]
pub enum ReadError {
    #[error("{0}")]
    Damaged(String),
    #[error("{0}")]
    Unsupported(String),
    #[error("{0}")]
    Refused(Refusal),
    #[error("the conversion was cancelled")]
    Cancelled,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
