#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpecialKind {
    CharDevice,
    BlockDevice,
    Fifo,
    Socket,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Directory,
    Symlink { target: Vec<u8> },
    Hardlink { target: Vec<u8> },
    Special(SpecialKind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Timestamp {
    pub seconds: i64,
    pub nanos: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeResolution {
    Nanos,
    HundredNanos,
    Seconds,
    TwoSeconds,
}

impl TimeResolution {
    pub fn truncate(self, time: Timestamp) -> Timestamp {
        match self {
            Self::Nanos => time,
            Self::HundredNanos => Timestamp {
                seconds: time.seconds,
                nanos: time.nanos - time.nanos % 100,
            },
            Self::Seconds => Timestamp {
                seconds: time.seconds,
                nanos: 0,
            },
            Self::TwoSeconds => Timestamp {
                seconds: time.seconds - time.seconds.rem_euclid(2),
                nanos: 0,
            },
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Nanos => "nanoseconds",
            Self::HundredNanos => "100-nanosecond steps",
            Self::Seconds => "whole seconds",
            Self::TwoSeconds => "two-second steps",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Owner {
    pub uid: u32,
    pub gid: u32,
}

pub(super) const READ_ONLY_ATTRIBUTE: u32 = 0x01;
pub(super) const READ_ONLY_MODE: u32 = 0o444;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: Vec<u8>,
    pub kind: EntryKind,
    pub size: u64,
    pub compressed_size: Option<u64>,
    pub method: &'static str,
    pub encrypted: bool,
    pub modified: Option<Timestamp>,
    pub zoneless_time: bool,
    pub mode: Option<u32>,
    pub owner: Option<Owner>,
    pub xattrs: Vec<(Vec<u8>, Vec<u8>)>,
    pub backslash_separators: bool,
}

impl Entry {
    pub fn new(name: impl Into<Vec<u8>>, kind: EntryKind, size: u64) -> Self {
        Self {
            name: name.into(),
            kind,
            size,
            compressed_size: None,
            method: "stored",
            encrypted: false,
            modified: None,
            zoneless_time: false,
            mode: None,
            owner: None,
            xattrs: Vec::new(),
            backslash_separators: false,
        }
    }

    pub fn has_body(&self) -> bool {
        matches!(self.kind, EntryKind::File | EntryKind::Hardlink { .. })
    }

    pub(super) fn read_only_attribute(&self) -> u32 {
        let read_only =
            self.kind == EntryKind::File && self.mode.is_some_and(|mode| mode & 0o222 == 0);
        u32::from(read_only) * READ_ONLY_ATTRIBUTE
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerInfo {
    pub format: &'static str,
    pub encrypted_headers: bool,
    pub multi_volume: bool,
    pub self_extracting: bool,
    pub declared_entries: Option<u64>,
    pub mac_metadata_entries: u64,
    pub declared_bytes: Option<u64>,
}

impl ContainerInfo {
    pub fn new(format: &'static str) -> Self {
        Self {
            format,
            encrypted_headers: false,
            multi_volume: false,
            self_extracting: false,
            declared_entries: None,
            mac_metadata_entries: 0,
            declared_bytes: None,
        }
    }
}
