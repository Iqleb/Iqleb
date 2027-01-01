use crate::input_format::INPUT_EXTENSIONS;
use crate::unsupported::{known_unsupported, KnownUnsupported, UnsupportedReason};
use crate::MissingAddon;
use std::fmt;
use std::path::Path;

pub const COMPRESSION_EXTENSIONS: &[&str] = &["gz", "zst", "zstd", "bz2", "xz", "lzma"];

pub const DECOMPRESSED_INPUT_EXTENSIONS: &[&str] =
    &["csv", "tsv", "psv", "txt", "json", "jsonl", "ndjson"];

pub(crate) const UNREGISTERED_RAW_EXTENSIONS: &[&str] = &[
    "arw", "srf", "sr2", "rw2", "raf", "orf", "crw", "mrw", "x3f", "3fr", "fff", "iiq", "rwl",
    "erf", "kdc", "dcr", "mef", "mos", "ari", "raw", "gpr", "ori", "cap",
];

fn unregistered_raw_extension(path: &str) -> Option<String> {
    let extension = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
    UNREGISTERED_RAW_EXTENSIONS
        .contains(&extension.as_str())
        .then_some(extension)
}

fn known_refusal(f: &mut fmt::Formatter<'_>, path: &str, known: &KnownUnsupported) -> fmt::Result {
    let name = known.name;
    write!(
        f,
        "'{path}': Iqleb doesn't convert {name}. It isn't built in because "
    )?;
    match known.reason {
        UnsupportedReason::Patent => {
            write!(f, "{name} isn't confirmed free of patent claims.")
        }
        UnsupportedReason::NoSpecification => {
            write!(f, "{name} has no published specification.")
        }
        UnsupportedReason::NoQualifyingEngine => {
            write!(f, "no reader for {name} meets Iqleb's rules.")
        }
        UnsupportedReason::WouldEditContent => write!(
            f,
            "turning {name} sensor data into a picture means editing it, which Iqleb never does."
        ),
    }
}

fn extension_refusal(f: &mut fmt::Formatter<'_>, path: &str) -> fmt::Result {
    let listed = INPUT_EXTENSIONS
        .iter()
        .map(|extension| format!(".{extension}"))
        .collect::<Vec<_>>()
        .join(", ");
    let listed = match listed.rsplit_once(", ") {
        Some((rest, last)) => format!("{rest} and {last}"),
        None => listed,
    };
    write!(
        f,
        "'{path}' has an unrecognized extension. Iqleb reads {listed} files. Tabular text inputs may also end in .gz, .zst, .zstd, .bz2, .xz or .lzma."
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsupportedInputFormat {
    pub path: String,
}

impl fmt::Display for UnsupportedInputFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if Path::new(&self.path).is_dir() {
            return write!(
                f,
                "'{}' is a directory; pass the files inside it, not the folder.",
                self.path
            );
        }
        match Path::new(&self.path)
            .extension()
            .and_then(|extension| extension.to_str())
            .and_then(known_unsupported)
        {
            Some(known) => known_refusal(f, &self.path, known)?,
            None => extension_refusal(f, &self.path)?,
        }
        match unregistered_raw_extension(&self.path) {
            Some(extension) => write!(
                f,
                " .{extension} is a camera RAW container whose preview Iqleb does not read; export a JPEG or TIFF from your RAW tool."
            ),
            None => Ok(()),
        }
    }
}

impl std::error::Error for UnsupportedInputFormat {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsupportedCompressedInput {
    pub path: String,
}

impl fmt::Display for UnsupportedCompressedInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "'{}' has a compression suffix, but Iqleb decompresses only .csv, .tsv, .psv, .txt, .json, .jsonl and .ndjson inputs. Extract the file first, then convert what's inside.",
            self.path
        )
    }
}

impl std::error::Error for UnsupportedCompressedInput {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnsupportedInput {
    Format(UnsupportedInputFormat),
    Addon(MissingAddon),
    Compression(UnsupportedCompressedInput),
}

impl UnsupportedInput {
    pub fn path(&self) -> &str {
        match self {
            UnsupportedInput::Format(error) => &error.path,
            UnsupportedInput::Addon(error) => &error.path,
            UnsupportedInput::Compression(error) => &error.path,
        }
    }
}

impl fmt::Display for UnsupportedInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UnsupportedInput::Format(error) => error.fmt(f),
            UnsupportedInput::Addon(error) => error.fmt(f),
            UnsupportedInput::Compression(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for UnsupportedInput {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum Compression {
    None,
    Gzip,
    Zstd,
    Bzip2,
    Xz,
    Lzma,
}

impl Compression {
    pub fn from_path(path: &Path) -> Compression {
        match path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref()
        {
            Some("gz") => Compression::Gzip,
            Some("zst") | Some("zstd") => Compression::Zstd,
            Some("bz2") => Compression::Bzip2,
            Some("xz") => Compression::Xz,
            Some("lzma") => Compression::Lzma,
            _ => Compression::None,
        }
    }

    pub fn is_compressed(self) -> bool {
        !matches!(self, Compression::None)
    }
}

pub(crate) fn format_extension(path: &Path) -> Option<String> {
    let last = path.extension().and_then(|e| e.to_str())?;
    if last.eq_ignore_ascii_case("zip") && has_inner_extension(path, "fb2") {
        return Some("fb2.zip".to_string());
    }
    if Compression::from_path(path).is_compressed() {
        Path::new(path.file_stem()?)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_string())
    } else {
        Some(last.to_string())
    }
}

fn has_inner_extension(path: &Path, wanted: &str) -> bool {
    path.file_stem()
        .and_then(|stem| Path::new(stem).extension())
        .and_then(|e| e.to_str())
        .is_some_and(|inner| inner.eq_ignore_ascii_case(wanted))
}
