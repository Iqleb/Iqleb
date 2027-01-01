use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::detail::Ours;
use crate::format::{Compression, InputFormat, OutputFormat};
use crate::IqlebError;

use super::TempOutput;

pub(crate) fn resolves_to_same_file(input: &Path, output: &Path) -> bool {
    let output_absent =
        std::fs::symlink_metadata(output).is_err_and(|e| e.kind() == ErrorKind::NotFound);
    if !output_absent {
        if let (Ok(a), Ok(b)) = (input.canonicalize(), output.canonicalize()) {
            return a == b;
        }
    }
    match (std::path::absolute(input), std::path::absolute(output)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

const SQLITE_COMPANION_SUFFIXES: [&str; 3] = ["-wal", "-shm", "-journal"];

fn comparable_path(path: &Path) -> Option<PathBuf> {
    let resolved = path.canonicalize().ok().or_else(|| {
        let name = path.file_name()?;
        let directory = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        Some(directory.canonicalize().ok()?.join(name))
    })?;
    Some(if cfg!(any(windows, target_os = "macos")) {
        PathBuf::from(resolved.to_string_lossy().to_lowercase())
    } else {
        resolved
    })
}

fn is_sqlite_companion_of(input: &Path, output: &Path) -> bool {
    let Some(output) = comparable_path(output) else {
        return false;
    };
    let databases = [Some(input.to_path_buf()), input.canonicalize().ok()];
    let collides = databases.iter().flatten().any(|database| {
        SQLITE_COMPANION_SUFFIXES.iter().any(|suffix| {
            let mut companion = database.as_os_str().to_owned();
            companion.push(suffix);
            comparable_path(Path::new(&companion)).is_some_and(|path| path == output)
        })
    });
    collides
}

pub fn check_output_is_not_input(
    input: &Path,
    output: &Path,
    format: InputFormat,
) -> Result<(), IqlebError> {
    if resolves_to_same_file(input, output) {
        return Err(IqlebError::OutputIsInput {
            path: input.display().to_string(),
        });
    }
    if format == InputFormat::Sqlite && is_sqlite_companion_of(input, output) {
        return Err(IqlebError::OutputIsInput {
            path: output.display().to_string(),
        });
    }
    Ok(())
}

pub fn output_path_exists(output: &Path) -> bool {
    std::fs::symlink_metadata(output).is_ok() || {
        #[cfg(windows)]
        {
            is_windows_device_output(output)
        }
        #[cfg(not(windows))]
        {
            false
        }
    }
}

pub fn output_path_has_trailing_separator(output: &Path) -> bool {
    output
        .as_os_str()
        .as_encoded_bytes()
        .last()
        .is_some_and(|last| *last == b'/' || cfg!(windows) && *last == b'\\')
}

pub fn validate_output_path(output: &Path) -> Result<(), IqlebError> {
    if output_path_has_trailing_separator(output) {
        return Err(IqlebError::write_ours(output, Ours::OutputNotRegularFile));
    }
    #[cfg(windows)]
    {
        if is_windows_device_output(output) {
            return Err(IqlebError::write_ours(output, Ours::OutputNotRegularFile));
        }
        use std::os::windows::ffi::OsStrExt;
        if output
            .file_name()
            .is_some_and(|name| name.encode_wide().any(|unit| unit == u16::from(b':')))
        {
            return Err(IqlebError::write_ours(
                output,
                Ours::OutputNameRejected {
                    message: "Windows file names cannot contain ':'".to_string(),
                },
            ));
        }
    }
    Ok(())
}

#[cfg(windows)]
fn is_windows_device_output(output: &Path) -> bool {
    use std::path::{Component, Prefix};

    if matches!(
        output.components().next(),
        Some(Component::Prefix(prefix))
            if matches!(
                prefix.kind(),
                Prefix::Verbatim(_) | Prefix::VerbatimUNC(_, _) | Prefix::VerbatimDisk(_)
            )
    ) {
        return false;
    }
    let Some(name) = output.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let stem = name
        .trim_end_matches([' ', '.'])
        .split(['.', ':'])
        .next()
        .unwrap_or_default();
    let reserved = ["NUL", "CON", "PRN", "AUX", "CONIN$", "CONOUT$"]
        .iter()
        .any(|device| stem.eq_ignore_ascii_case(device));
    let bytes = stem.as_bytes();
    let Some(prefix) = bytes.get(..3) else {
        return reserved;
    };
    let suffix = bytes.get(3..).unwrap_or_default();
    let port = (prefix.eq_ignore_ascii_case(b"COM") || prefix.eq_ignore_ascii_case(b"LPT"))
        && ((suffix.len() == 1 && (b'1'..=b'9').contains(&suffix[0]))
            || suffix == [0xc2, 0xb2]
            || suffix == [0xc2, 0xb3]
            || suffix == [0xc2, 0xb9]);
    reserved || port
}

pub(super) fn reservation_failure(directory: &Path, error: &std::io::Error) -> IqlebError {
    let message = error.to_string();
    let detail = if crate::error::is_out_of_descriptors(error) {
        Ours::OutputOpenFileLimit { message }
    } else {
        Ours::OutputDirectoryReservationFailed { message }
    };
    IqlebError::write_ours(directory, detail)
}

pub(crate) fn preflight_output_directory(output: &Path) -> Result<(), IqlebError> {
    validate_output_path(output)?;
    let existing = std::fs::symlink_metadata(output);
    if existing.as_ref().is_ok_and(|metadata| !metadata.is_file()) {
        return Err(IqlebError::write_ours(output, Ours::OutputNotRegularFile));
    }
    let directory = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let temp = TempOutput::reserve(output).map_err(|error| {
        if error.kind() == ErrorKind::InvalidFilename {
            IqlebError::write_ours(
                output,
                Ours::OutputNameRejected {
                    message: error.to_string(),
                },
            )
        } else {
            reservation_failure(directory, &error)
        }
    })?;
    drop(temp);
    match existing {
        Err(error) if error.kind() == ErrorKind::InvalidFilename => Err(IqlebError::write_ours(
            output,
            Ours::OutputNameRejected {
                message: error.to_string(),
            },
        )),
        _ => Ok(()),
    }
}

fn names_archive(output: &Path, to: OutputFormat, compression: Compression) -> bool {
    let tar_named = output.file_stem().is_some_and(|stem| {
        let inner = Path::new(stem).extension().unwrap_or(stem);
        inner.eq_ignore_ascii_case("tar") || inner.eq_ignore_ascii_case(".tar")
    });
    match to {
        OutputFormat::TarGz => tar_named && compression == Compression::Gzip,
        OutputFormat::TarZst => tar_named && compression == Compression::Zstd,
        OutputFormat::TarXz => tar_named && compression == Compression::Xz,
        OutputFormat::TarBz2 => tar_named && compression == Compression::Bzip2,
        OutputFormat::Gz => compression == Compression::Gzip,
        OutputFormat::Zst => compression == Compression::Zstd,
        OutputFormat::Xz => compression == Compression::Xz,
        OutputFormat::Bz2 => compression == Compression::Bzip2,
        _ => false,
    }
}

pub(crate) fn check_output_compression(output: &Path, to: OutputFormat) -> Result<(), IqlebError> {
    let compression = Compression::from_path(output);
    if compression.is_compressed()
        && !names_archive(output, to, compression)
        && !matches!(
            to,
            OutputFormat::Csv
                | OutputFormat::Tsv
                | OutputFormat::Psv
                | OutputFormat::DelimitedText
                | OutputFormat::Json
                | OutputFormat::Jsonl
        )
    {
        return Err(IqlebError::UnsupportedCompressedOutput {
            path: output.display().to_string(),
            to,
        });
    }
    Ok(())
}

pub(crate) fn output_len(output: &Path) -> Result<u64, IqlebError> {
    std::fs::metadata(output)
        .map(|metadata| metadata.len())
        .map_err(|e| IqlebError::write_foreign(output, e))
}
