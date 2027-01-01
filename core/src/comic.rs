use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use crate::archive::{
    self, walk_files, ArchiveError, ArchiveFormat, ArchiveLimits, FileBody, Refusal, CHUNK_BYTES,
};
use crate::cancel::ConversionCancellation;
use crate::{Detail, IqlebError, Ours};

mod info;
mod order;

pub(crate) use info::ComicInfo;

pub(crate) const MAX_IMAGE_BYTES: u64 = 2 << 30;
const MAX_INFO_BYTES: u64 = 1 << 20;
const PAGE_EXTENSIONS: [&str; 8] = ["jpg", "jpeg", "png", "gif", "webp", "bmp", "tif", "tiff"];

pub(crate) struct Book {
    pub(crate) _spool: TempDir,
    pub(crate) pages: Vec<PathBuf>,
    pub(crate) entries: Vec<String>,
    pub(crate) info: ComicInfo,
    pub(crate) ignored: u64,
}

enum Role {
    Page(&'static str),
    Info,
    Ignored,
}

fn role(name: &[u8], size: u64) -> Role {
    let parts: Vec<&[u8]> = name
        .split(|byte| *byte == b'/')
        .filter(|part| !part.is_empty() && *part != b".")
        .collect();
    let Some(last) = parts.last() else {
        return Role::Ignored;
    };
    if parts.contains(&b"__MACOSX".as_slice()) || last.starts_with(b"._") {
        return Role::Ignored;
    }
    if parts.len() == 1 && last.eq_ignore_ascii_case(b"ComicInfo.xml") {
        return if size <= MAX_INFO_BYTES {
            Role::Info
        } else {
            Role::Ignored
        };
    }
    let extension = last.rsplit(|byte| *byte == b'.').next().unwrap_or_default();
    PAGE_EXTENSIONS
        .into_iter()
        .find(|known| extension.eq_ignore_ascii_case(known.as_bytes()))
        .filter(|_| size > 0 && last.len() > extension.len() + 1)
        .map_or(Role::Ignored, Role::Page)
}

fn read_all<R: archive::EntryReader>(
    body: &mut FileBody<'_, R>,
    mut sink: impl FnMut(&[u8]) -> Result<(), IqlebError>,
) -> Result<(), IqlebError> {
    let mut buffer = vec![0_u8; CHUNK_BYTES];
    loop {
        let read = body.read_some(&mut buffer)?;
        if read == 0 {
            return Ok(());
        }
        sink(&buffer[..read])?;
    }
}

pub(crate) fn unpack(
    input: &Path,
    output: &Path,
    source: ArchiveFormat,
    limits: &ArchiveLimits,
    cancellation: &ConversionCancellation,
) -> Result<Book, IqlebError> {
    let mut reader = archive::open_reader_with(source, input, limits, cancellation)
        .map_err(|error| archive::read_failure(input, error))?;
    let directory = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut spool = tempfile::Builder::new();
    spool.prefix(".iqleb-comic-");
    #[cfg(unix)]
    spool.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
    let spool = spool
        .tempdir_in(directory)
        .map_err(|error| IqlebError::write_foreign(output, error))?;
    let ceiling = crate::fanout::fanout_ceiling();
    let mut found: Vec<(Vec<u8>, &'static str, PathBuf)> = Vec::new();
    let mut info = ComicInfo::default();
    let mut image_bytes = 0_u64;
    let mut unreadable_info = false;
    let walked = walk_files(
        input,
        &mut reader,
        limits,
        cancellation,
        |name, _, body| match role(name, body.declared()) {
            Role::Ignored => Ok(false),
            Role::Info => {
                let mut bytes = Vec::new();
                read_all(body, |chunk| {
                    bytes.extend_from_slice(chunk);
                    Ok(())
                })?;
                match info::parse(&bytes) {
                    Some(parsed) => {
                        info = parsed;
                        Ok(true)
                    }
                    None => {
                        unreadable_info = true;
                        Ok(false)
                    }
                }
            }
            Role::Page(extension) => {
                if found.len() >= ceiling {
                    return Err(IqlebError::WriteFailed {
                        path: output.display().to_string(),
                        detail: Detail::ours(Ours::PdfTooManyPages {
                            limit: iqleb_image::grouped(u32::try_from(ceiling).unwrap_or(u32::MAX)),
                        }),
                    });
                }
                image_bytes = image_bytes.saturating_add(body.declared());
                if image_bytes > MAX_IMAGE_BYTES {
                    return Err(ArchiveError::Refused(Refusal::TotalBytes {
                        path: input.display().to_string(),
                        bytes: image_bytes,
                        limit: MAX_IMAGE_BYTES,
                    })
                    .into());
                }
                let path = spool
                    .path()
                    .join(format!("arrival-{:06}.{extension}", found.len()));
                let mut file = File::create(&path)
                    .map_err(|error| IqlebError::write_foreign(output, error))?;
                read_all(body, |chunk| {
                    file.write_all(chunk)
                        .map_err(|error| IqlebError::write_foreign(output, error))
                })?;
                found.push((name.to_vec(), extension, path));
                Ok(true)
            }
        },
    )?;
    found.sort_by(|a, b| order::natural_cmp(&a.0, &b.0));
    let mut pages = Vec::new();
    let mut entries = Vec::new();
    for (position, (name, extension, arrived)) in found.into_iter().enumerate() {
        let path = spool
            .path()
            .join(format!("page-{:06}.{extension}", position + 1));
        std::fs::rename(&arrived, &path)
            .map_err(|error| IqlebError::write_foreign(output, error))?;
        pages.push(path);
        entries.push(archive::shown(&name));
    }
    if pages.is_empty() {
        return Err(IqlebError::read_detail(
            input,
            Detail::media_refused("it holds no page images (JPEG, PNG, GIF, WebP, BMP or TIFF)"),
        ));
    }
    Ok(Book {
        _spool: spool,
        pages,
        entries,
        info,
        ignored: walked.ignored,
    })
}
