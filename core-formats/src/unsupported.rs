#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnsupportedReason {
    Patent,
    NoSpecification,
    NoQualifyingEngine,
    WouldEditContent,
}

impl UnsupportedReason {
    pub const fn id(self) -> &'static str {
        match self {
            UnsupportedReason::Patent => "patent",
            UnsupportedReason::NoSpecification => "no-specification",
            UnsupportedReason::NoQualifyingEngine => "no-qualifying-engine",
            UnsupportedReason::WouldEditContent => "would-edit-content",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KnownUnsupported {
    pub extensions: &'static [&'static str],
    pub name: &'static str,
    pub reason: UnsupportedReason,
}

const fn known(
    extensions: &'static [&'static str],
    name: &'static str,
    reason: UnsupportedReason,
) -> KnownUnsupported {
    KnownUnsupported {
        extensions,
        name,
        reason,
    }
}

pub const KNOWN_UNSUPPORTED: &[KnownUnsupported] = &[
    known(&["heic", "heif"], "HEIC", UnsupportedReason::Patent),
    known(&["avif"], "AVIF", UnsupportedReason::Patent),
    known(&["jxl"], "JPEG XL", UnsupportedReason::Patent),
    known(
        &["jp2", "j2k", "jpf", "jpx"],
        "JPEG 2000",
        UnsupportedReason::Patent,
    ),
    known(
        &["arw", "rw2", "raf", "orf"],
        "Camera RAW",
        UnsupportedReason::WouldEditContent,
    ),
    known(&["aac"], "AAC", UnsupportedReason::Patent),
    known(&["opus"], "Opus", UnsupportedReason::Patent),
    known(&["amr"], "AMR", UnsupportedReason::NoQualifyingEngine),
    known(&["wma"], "WMA", UnsupportedReason::NoQualifyingEngine),
    known(&["wmv"], "WMV", UnsupportedReason::NoQualifyingEngine),
    known(&["asf"], "ASF", UnsupportedReason::NoQualifyingEngine),
    known(&["avi"], "AVI", UnsupportedReason::NoQualifyingEngine),
    known(&["flv"], "FLV", UnsupportedReason::NoQualifyingEngine),
    known(&["ogv"], "OGV", UnsupportedReason::NoQualifyingEngine),
    known(&["wv"], "WavPack", UnsupportedReason::NoQualifyingEngine),
    known(
        &["ape"],
        "Monkey's Audio",
        UnsupportedReason::NoQualifyingEngine,
    ),
    known(&["pages"], "Pages", UnsupportedReason::NoSpecification),
    known(&["numbers"], "Numbers", UnsupportedReason::NoSpecification),
    known(&["key"], "Keynote", UnsupportedReason::NoSpecification),
    known(&["ppt"], "PPT", UnsupportedReason::NoQualifyingEngine),
    known(&["doc"], "DOC", UnsupportedReason::NoQualifyingEngine),
    known(
        &["msg"],
        "Outlook MSG",
        UnsupportedReason::NoQualifyingEngine,
    ),
    known(&["rar"], "RAR", UnsupportedReason::NoQualifyingEngine),
    known(&["djvu", "djv"], "DjVu", UnsupportedReason::Patent),
    known(&["xps", "oxps"], "XPS", UnsupportedReason::Patent),
    known(
        &["mdb", "accdb"],
        "Access",
        UnsupportedReason::NoSpecification,
    ),
    known(
        &["sav", "zsav"],
        "SPSS",
        UnsupportedReason::NoQualifyingEngine,
    ),
    known(
        &["mobi", "azw3", "prc"],
        "Kindle",
        UnsupportedReason::NoSpecification,
    ),
    known(&["sas7bdat"], "SAS", UnsupportedReason::NoSpecification),
];

pub fn known_unsupported(extension: &str) -> Option<&'static KnownUnsupported> {
    let extension = extension.to_ascii_lowercase();
    KNOWN_UNSUPPORTED
        .iter()
        .find(|entry| entry.extensions.contains(&extension.as_str()))
}
