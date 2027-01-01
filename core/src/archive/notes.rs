use super::entry::TimeResolution;
use crate::note::{NoteDetail, NoteKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArchiveNote {
    SpecialDropped {
        count: u64,
    },
    HardlinksCopied {
        count: u64,
    },
    TimesRounded {
        count: u64,
        resolution: TimeResolution,
        format: &'static str,
    },
    TimesClamped {
        count: u64,
        format: &'static str,
    },
    ModesDropped {
        count: u64,
        format: &'static str,
    },
    OwnersDropped {
        count: u64,
        format: &'static str,
    },
    XattrsDropped {
        count: u64,
        format: &'static str,
    },
    WindowsNames {
        count: u64,
    },
    CaseCollisions {
        count: u64,
    },
    GzipMembers {
        count: u64,
    },
    IsoNames {
        names: &'static str,
    },
    DataAfterEnd,
    UdfNotRead,
}

impl ArchiveNote {
    pub fn code(&self) -> &'static str {
        match self {
            Self::SpecialDropped { .. } => "archive-special-dropped",
            Self::HardlinksCopied { .. } => "archive-hardlinks-copied",
            Self::TimesRounded { .. } => "archive-times-rounded",
            Self::TimesClamped { .. } => "archive-times-clamped",
            Self::ModesDropped { .. } => "archive-modes-dropped",
            Self::OwnersDropped { .. } => "archive-owners-dropped",
            Self::XattrsDropped { .. } => "archive-xattrs-dropped",
            Self::WindowsNames { .. } => "archive-windows-names",
            Self::CaseCollisions { .. } => "archive-case-collisions",
            Self::GzipMembers { .. } => "archive-gzip-members",
            Self::IsoNames { .. } => "archive-iso-names",
            Self::DataAfterEnd => "archive-data-after-end",
            Self::UdfNotRead => "archive-udf-not-read",
        }
    }

    pub fn kind(&self) -> NoteKind {
        match self {
            Self::SpecialDropped { .. } => NoteKind::ArchiveSpecialDropped,
            Self::HardlinksCopied { .. } => NoteKind::ArchiveHardlinksCopied,
            Self::TimesRounded { .. } => NoteKind::ArchiveTimesRounded,
            Self::TimesClamped { .. } => NoteKind::ArchiveTimesClamped,
            Self::ModesDropped { .. } => NoteKind::ArchiveModesDropped,
            Self::OwnersDropped { .. } => NoteKind::ArchiveOwnersDropped,
            Self::XattrsDropped { .. } => NoteKind::ArchiveXattrsDropped,
            Self::WindowsNames { .. } => NoteKind::ArchiveWindowsNames,
            Self::CaseCollisions { .. } => NoteKind::ArchiveCaseCollisions,
            Self::GzipMembers { .. } => NoteKind::ArchiveGzipMembers,
            Self::IsoNames { .. } => NoteKind::ArchiveIsoNames,
            Self::DataAfterEnd => NoteKind::ArchiveDataAfterEnd,
            Self::UdfNotRead => NoteKind::ArchiveUdfNotRead,
        }
    }

    pub fn count(&self) -> u64 {
        match self {
            Self::SpecialDropped { count }
            | Self::HardlinksCopied { count }
            | Self::TimesRounded { count, .. }
            | Self::TimesClamped { count, .. }
            | Self::ModesDropped { count, .. }
            | Self::OwnersDropped { count, .. }
            | Self::XattrsDropped { count, .. }
            | Self::WindowsNames { count }
            | Self::CaseCollisions { count }
            | Self::GzipMembers { count } => *count,
            Self::IsoNames { .. } | Self::DataAfterEnd | Self::UdfNotRead => 1,
        }
    }

    pub fn detail(&self) -> NoteDetail {
        NoteDetail {
            count: Some(self.count()),
            ..NoteDetail::new(self.kind())
        }
    }

    pub fn is_loss(&self) -> bool {
        !matches!(
            self,
            Self::WindowsNames { .. }
                | Self::CaseCollisions { .. }
                | Self::GzipMembers { .. }
                | Self::IsoNames { .. }
        )
    }

    pub fn text(&self) -> String {
        match self {
            Self::SpecialDropped { count } => format!(
                "Left out {}: devices, FIFOs and sockets are not copied.",
                counted(*count, "special file")
            ),
            Self::HardlinksCopied { count } => format!(
                "Stored {} as separate copies of the files they pointed to.",
                counted(*count, "hard link")
            ),
            Self::TimesRounded {
                count,
                resolution,
                format,
            } => format!(
                "Rounded {} down to {}, the precision {format} holds.",
                counted(*count, "modification time"),
                resolution.label()
            ),
            Self::TimesClamped { count, format } => format!(
                "Moved {} into the date range {format} holds.",
                counted(*count, "modification time")
            ),
            Self::ModesDropped { count, format } => format!(
                "Left out the permissions of {}: {format} does not hold them.",
                counted(*count, "entry")
            ),
            Self::OwnersDropped { count, format } => format!(
                "Left out the owner and group of {}: {format} does not hold them.",
                counted(*count, "entry")
            ),
            Self::XattrsDropped { count, format } => format!(
                "Left out the extended attributes of {}: {format} does not hold them.",
                counted(*count, "entry")
            ),
            Self::WindowsNames { count } => format!(
                "{} cannot be created on Windows as named; they were copied unchanged.",
                capitalised(&counted(*count, "entry name"))
            ),
            Self::CaseCollisions { count } => format!(
                "{} differ from another only in letter case and clash on Windows and macOS; they were copied unchanged.",
                capitalised(&counted(*count, "entry name"))
            ),
            Self::IsoNames { names } => format!(
                "Read entry names from the image's {names} names, the best set it holds."
            ),
            Self::DataAfterEnd => "Read the TAR archive up to its end marker. The file holds more data after it, such as a second archive joined to the first, and that data was left out.".to_string(),
            Self::UdfNotRead => "Read only the image's ISO 9660 files. It also holds a UDF file system, which Iqleb does not read and which may hold other files.".to_string(),
            Self::GzipMembers { count } => format!(
                "The gzip file holds {count} joined members; they were read as one continuous file, as RFC 1952 defines."
            ),
        }
    }
}

fn counted(count: u64, noun: &str) -> String {
    match (count, noun.strip_suffix('y')) {
        (1, _) => format!("1 {noun}"),
        (_, Some(stem)) => format!("{count} {stem}ies"),
        _ => format!("{count} {noun}s"),
    }
}

fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}
