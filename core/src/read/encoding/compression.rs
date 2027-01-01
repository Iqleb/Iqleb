use std::fmt;
use std::io::Read;
use std::path::Path;

use crate::{Compression, Detail, IqlebError, DECOMPRESSED_INPUT_EXTENSIONS};

#[derive(Debug)]
pub(in crate::read) struct UnannouncedCompression {
    name: &'static str,
    suffix: &'static str,
    pub(super) extension: String,
    nested: bool,
}

impl fmt::Display for UnannouncedCompression {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.nested {
            write!(
                f,
                "the decompressed content holds {}-compressed data again; decompress it once first",
                self.name
            )
        } else if DECOMPRESSED_INPUT_EXTENSIONS
            .iter()
            .any(|extension| extension.eq_ignore_ascii_case(&self.extension))
        {
            write!(
                f,
                "it holds {}-compressed data; give the file the suffix .{}.{}, or decompress it first",
                self.name, self.extension, self.suffix
            )
        } else {
            write!(
                f,
                "it holds {}-compressed data; decompress it first",
                self.name
            )
        }
    }
}

impl std::error::Error for UnannouncedCompression {}

fn text_extension(path: &Path) -> String {
    let named = if Compression::from_path(path).is_compressed() {
        Path::new(path.file_stem().unwrap_or_default()).extension()
    } else {
        path.extension()
    };
    named
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_string()
}

fn compression_signature(head: &[u8]) -> Option<(&'static str, &'static str)> {
    let bzip2_block = |rest: &[u8]| {
        rest.starts_with(b"1AY&SY")
            && rest[6..]
                .iter()
                .take(64)
                .any(|&b| b >= 0x80 || (b.is_ascii_control() && !b.is_ascii_whitespace()))
    };
    if head.starts_with(&[0x1f, 0x8b, 0x08]) {
        Some(("gzip", "gz"))
    } else if head.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        Some(("zstd", "zst"))
    } else if head.starts_with(&[0xfd, b'7', b'z', b'X', b'Z', 0x00]) {
        Some(("xz", "xz"))
    } else if head.starts_with(b"BZh")
        && head
            .get(3)
            .is_some_and(|level| (b'1'..=b'9').contains(level))
        && bzip2_block(&head[4..])
    {
        Some(("bzip2", "bz2"))
    } else {
        None
    }
}

pub(in crate::read) fn detect_unannounced_compression(
    head: &[u8],
    path: &Path,
) -> Option<UnannouncedCompression> {
    let (name, suffix) = compression_signature(head)?;
    Some(UnannouncedCompression {
        name,
        suffix,
        extension: text_extension(path),
        nested: Compression::from_path(path).is_compressed(),
    })
}

const MISMATCH_HEAD: usize = 4096;

pub(in crate::read) fn compression_mismatch(path: &Path) -> Option<IqlebError> {
    let (announced, suffix) = match Compression::from_path(path) {
        Compression::Gzip => ("gzip", "gz"),
        Compression::Zstd => ("zstd", "zst"),
        Compression::Bzip2 => ("bzip2", "bz2"),
        Compression::Xz => ("xz", "xz"),
        Compression::None | Compression::Lzma => return None,
    };
    let mut head = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MISMATCH_HEAD as u64)
        .read_to_end(&mut head)
        .ok()?;
    let signature: &[u8] = match announced {
        "gzip" => &[0x1f, 0x8b],
        "zstd" => &[0x28, 0xb5, 0x2f, 0xfd],
        "bzip2" => b"BZh",
        _ => &[0xfd, b'7', b'z', b'X', b'Z', 0x00],
    };
    let shared = head.len().min(signature.len());
    if head.is_empty() || head[..shared] == signature[..shared] {
        return None;
    }
    let stem = path.file_stem()?.to_string_lossy();
    let detail = match compression_signature(&head) {
        Some((real, real_suffix)) => {
            format!("it holds {real}-compressed data; rename it to {stem}.{real_suffix}")
        }
        None if head
            .iter()
            .all(|b| !b.is_ascii_control() || b.is_ascii_whitespace()) =>
        {
            format!("it is not compressed; drop the .{suffix} suffix ({stem})")
        }
        None => return None,
    };
    Some(IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name(format!("{announced}-compressed data")),
        detail: Detail::read_refused(detail),
    })
}
