use super::*;

pub(crate) fn conversion_target(
    format: InputFormat,
    requested: Option<TargetFormat>,
    output: Option<&Path>,
) -> Result<OutputFormat, String> {
    let target = resolved_target(format, requested, output)?;
    if let Some(refusal) = output
        .filter(|_| target == OutputFormat::Xlsx)
        .and_then(workbook_name_refusal)
    {
        return Err(refusal);
    }
    Ok(target)
}

fn workbook_name_refusal(path: &Path) -> Option<String> {
    let name = path.to_string_lossy();
    let named = Path::new(name.trim_end_matches(['.', ' ']));
    let extension = named.extension()?.to_str()?;
    let kind = match () {
        _ if extension.eq_ignore_ascii_case("xlsm") => {
            "a .xlsm extension, which Excel opens only as a macro-enabled workbook"
        }
        _ if extension.eq_ignore_ascii_case("xltx") => {
            "a .xltx extension, which Excel opens only as a template"
        }
        _ if extension.eq_ignore_ascii_case("xltm") => {
            "a .xltm extension, which Excel opens only as a macro-enabled template"
        }
        _ if extension.eq_ignore_ascii_case("xlam") => {
            "a .xlam extension, which Excel opens only as an add-in"
        }
        _ => return None,
    };
    Some(format!(
        "'{}' has {kind}, but Iqleb writes ordinary workbooks without macros; choose a .xlsx destination instead (for example, -o {}).",
        path.display(),
        named.with_extension("xlsx").display(),
    ))
}

fn tar_extension(path: &Path) -> Option<&'static str> {
    let path = normalized_inference_path(path);
    let stem = path.file_stem()?;
    let inner = Path::new(stem).extension().unwrap_or(stem);
    if !inner.eq_ignore_ascii_case("tar") && !inner.eq_ignore_ascii_case(".tar") {
        return None;
    }
    match Compression::from_path(&path) {
        Compression::Gzip => Some("tar.gz"),
        Compression::Zstd => Some("tar.zst"),
        Compression::Xz => Some("tar.xz"),
        Compression::Bzip2 => Some("tar.bz2"),
        _ => None,
    }
}

pub(crate) fn explicit_target(
    requested: Option<TargetFormat>,
    output: Option<&Path>,
) -> Option<OutputFormat> {
    if let Some(requested) = requested {
        return Some(OutputFormat::from(requested));
    }
    let named = output?;
    if let Some(extension) = tar_extension(named) {
        return OutputFormat::from_extension(extension);
    }
    let named = match named.file_stem() {
        Some(stem) if Compression::from_path(named).is_compressed() => Path::new(stem),
        _ => named,
    };
    let extension = named.extension()?.to_str()?;
    OutputFormat::from_extension(extension)
}

pub(crate) fn planned_target(
    format: InputFormat,
    requested: Option<TargetFormat>,
    output: Option<&Path>,
) -> Result<OutputFormat, PlanError> {
    if let Some(error) = matrix_refusal(format, requested) {
        return Err(PlanError::Core(error));
    }
    Ok(conversion_target(format, requested, output)?)
}

pub(crate) fn self_conversion_refusal(
    input: &Path,
    format: InputFormat,
    to: OutputFormat,
) -> Result<(), PlanError> {
    match iqleb_core::audio_self_conversion(input, format, to, &crate::convert::audio_options()) {
        Some(error) => Err(PlanError::Core(error)),
        None => Ok(()),
    }
}

pub(super) fn matrix_refusal(
    format: InputFormat,
    requested: Option<TargetFormat>,
) -> Option<IqlebError> {
    let target = OutputFormat::from(requested?);
    if format.family() == Family::Video && target.family() == Family::Video {
        return None;
    }
    let outputs = allowed_outputs(format);
    (!outputs.is_empty() && !outputs.contains(&target)).then_some(
        IqlebError::UnsupportedConversion {
            from: format,
            to: target,
        },
    )
}

pub(super) fn resolved_target(
    format: InputFormat,
    requested: Option<TargetFormat>,
    output: Option<&Path>,
) -> Result<OutputFormat, String> {
    let outputs = allowed_outputs(format);
    if outputs.is_empty() {
        return Err(format!(
            "{format} is available for read-only semantic inspection only; Iqleb has no conversion output for it."
        ));
    }
    if let Some(requested) = requested {
        if let Some(error) = matrix_refusal(format, Some(requested)) {
            return Err(error.to_string());
        }
        return Ok(OutputFormat::from(requested));
    }
    if let Some(path) = output {
        let named = match path.file_stem() {
            Some(stem) if Compression::from_path(path).is_compressed() => Path::new(stem),
            _ => path,
        };
        let named = normalized_inference_path(named);
        let extension = tar_extension(path)
            .or_else(|| named.extension().and_then(|ext| ext.to_str()))
            .filter(|ext| !ext.is_empty());
        if let Some(extension) = extension {
            if let Some(target) = outputs.iter().copied().find(|candidate| {
                candidate.extension().eq_ignore_ascii_case(extension)
                    || OutputFormat::from_extension(extension) == Some(*candidate)
            }) {
                return Ok(target);
            }
            if format.family() == Family::Video {
                if let Some(target) = OutputFormat::from_extension(extension)
                    .filter(|target| target.family() == Family::Video)
                {
                    return Ok(target);
                }
            }
            let names_a_real_format = OutputFormat::ALL
                .iter()
                .filter(|candidate| {
                    !matches!(
                        candidate,
                        OutputFormat::Gz | OutputFormat::Zst | OutputFormat::Xz | OutputFormat::Bz2
                    )
                })
                .any(|candidate| candidate.extension().eq_ignore_ascii_case(extension))
                || OutputFormat::from_extension(extension).is_some()
                || InputFormat::from_extension(extension).is_some();
            let is_video = format.family() == Family::Video;
            let names_audio = InputFormat::from_extension(extension)
                .is_some_and(|named| named.family() == Family::Audio);
            if names_a_real_format || is_video {
                if outputs.contains(&OutputFormat::Xlsx) {
                    if let Some(refusal) = workbook_name_refusal(path) {
                        return Err(refusal);
                    }
                }
                let suggested_output = if ["xls", "xlsb", "ods"]
                    .iter()
                    .any(|legacy| extension.eq_ignore_ascii_case(legacy))
                {
                    outputs
                        .iter()
                        .copied()
                        .find(|candidate| *candidate == OutputFormat::Xlsx)
                        .unwrap_or(outputs[0])
                } else if is_video && !names_audio {
                    container_for_most_streams(format)
                } else {
                    outputs[0]
                };
                return Err(format!(
                    "'{}' has a .{extension} extension, which doesn't match any output format Iqleb can produce from {format}; pass --to {} (for example, -o output.{}), or choose a destination extension that matches the target format.",
                    path.display(),
                    suggested_output.token(),
                    suggested_output.extension(),
                ));
            }
        }
    }
    let default = default_output_format(format);
    if outputs.contains(&default) {
        return Ok(default);
    }
    Err(format!(
        "{format} has no default conversion target; pass --to explicitly (for example, --to {}).",
        outputs[0].token()
    ))
}

fn container_for_most_streams(format: InputFormat) -> OutputFormat {
    match format {
        InputFormat::Webm => OutputFormat::Mkv,
        InputFormat::ThreeGp | InputFormat::ThreeG2 => OutputFormat::Mp4,
        _ => default_output_format(format),
    }
}

#[cfg(windows)]
fn normalized_inference_path(path: &Path) -> PathBuf {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    let Some(file_name) = path.file_name() else {
        return path.to_path_buf();
    };
    let mut units = file_name.encode_wide().collect::<Vec<_>>();
    while units
        .last()
        .is_some_and(|unit| *unit == b'.' as u16 || *unit == b' ' as u16)
    {
        units.pop();
    }
    if units.is_empty() {
        return path.to_path_buf();
    }
    path.with_file_name(std::ffi::OsString::from_wide(&units))
}

#[cfg(not(windows))]
fn normalized_inference_path(path: &Path) -> PathBuf {
    path.to_path_buf()
}
