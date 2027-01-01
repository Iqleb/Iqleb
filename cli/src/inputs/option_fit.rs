use std::path::Path;

use iqleb_core::archive::{self, ArchiveError, ArchiveFormat, EntryWriter};
use iqleb_core::audio::{self, AudioError, PcmEncoder, Quality};
use iqleb_core::subtitle::{write_microdvd, Captions};
use iqleb_core::{
    ConvertOptions, Detail, Family, ImageOptions, InputFormat, IqlebError, Ours, OutputFormat,
};

pub(crate) fn check_options_fit(
    input: &Path,
    output: &Path,
    format: InputFormat,
    options: &ConvertOptions,
) -> Result<(), IqlebError> {
    check_slide_dpi(input, format, options.to)?;
    check_lossless(format, options)?;
    check_archive_level(input, output, options).map_err(ArchiveError::Refused)?;
    check_frame_rate(output, options)?;
    check_audio(output, options).map_err(AudioError::Refused)?;
    Ok(())
}

pub(crate) fn check_slide_dpi(
    input: &Path,
    format: InputFormat,
    to: OutputFormat,
) -> Result<(), IqlebError> {
    let deck_image = format.family() == Family::Presentation
        && !matches!(to, OutputFormat::Pdf | OutputFormat::Pptx);
    if crate::convert::slide_dpi().is_none() || deck_image {
        return Ok(());
    }
    Err(option_refused(
        input,
        "a slide resolution applies only to a presentation converted to images",
    ))
}

pub(crate) fn check_svg_size(
    input: &Path,
    format: InputFormat,
    image: ImageOptions,
) -> Result<(), IqlebError> {
    if image.svg_size().is_none() || format == InputFormat::Svg {
        return Ok(());
    }
    Err(option_refused(
        input,
        "a raster size applies only to SVG input",
    ))
}

fn option_refused(input: &Path, message: &str) -> IqlebError {
    IqlebError::ReadFailed {
        path: input.display().to_string(),
        detail: Detail::Ours(Box::new(Ours::ImageRefused {
            message: message.to_string(),
        })),
    }
}

fn check_frame_rate(output: &Path, options: &ConvertOptions) -> Result<(), IqlebError> {
    if options.to != OutputFormat::MicroDvd {
        return Ok(());
    }
    write_microdvd(&Captions::default(), options.frame_rate)
        .map(|_| ())
        .map_err(|error| IqlebError::WriteFailed {
            path: output.display().to_string(),
            detail: Detail::Ours(Box::new(Ours::OutputRefused {
                message: error.to_string(),
            })),
        })
}

fn check_lossless(format: InputFormat, options: &ConvertOptions) -> Result<(), IqlebError> {
    let (name, reason) = match options.to {
        OutputFormat::Jpeg => ("JPEG", Ours::LosslessJpegIsLossy),
        OutputFormat::Gif => ("GIF", Ours::LosslessGifIsQuantized),
        _ => return Ok(()),
    };
    if !options.image.lossless() || !matches!(format.family(), Family::Image | Family::Presentation)
    {
        return Ok(());
    }
    Err(IqlebError::NoLosslessMode {
        format: name.to_string(),
        detail: Detail::Ours(Box::new(reason)),
    })
}

fn archive_target(to: OutputFormat) -> Option<ArchiveFormat> {
    Some(match to {
        OutputFormat::Zip => ArchiveFormat::Zip,
        OutputFormat::Tar => ArchiveFormat::Tar,
        OutputFormat::TarGz => ArchiveFormat::TarGz,
        OutputFormat::TarZst => ArchiveFormat::TarZst,
        OutputFormat::TarXz => ArchiveFormat::TarXz,
        OutputFormat::TarBz2 => ArchiveFormat::TarBz2,
        OutputFormat::SevenZ => ArchiveFormat::SevenZ,
        OutputFormat::Gz => ArchiveFormat::Gzip,
        OutputFormat::Zst => ArchiveFormat::Zstd,
        OutputFormat::Xz => ArchiveFormat::Xz,
        OutputFormat::Bz2 => ArchiveFormat::Bzip2,
        OutputFormat::Lz4 => ArchiveFormat::Lz4,
        _ => return None,
    })
}

fn check_archive_level(
    input: &Path,
    output: &Path,
    options: &ConvertOptions,
) -> Result<(), archive::Refusal> {
    let target = archive_target(options.to);
    let Some(writer) = target.and_then(archive::writer) else {
        return Ok(());
    };
    let caps = writer.caps();
    let output = output.display().to_string();
    match (options.archive_level, caps.levels) {
        (None, _) if archive::detect(input).is_ok_and(|source| source == target) => {
            Err(archive::Refusal::SameFormat {
                output,
                format: caps.format,
            })
        }
        (Some(_), None) => Err(archive::Refusal::LevelUnsupported {
            output,
            format: caps.format,
        }),
        (Some(level), Some((min, max))) if !(min..=max).contains(&level) => {
            Err(archive::Refusal::LevelRange {
                output,
                level,
                min,
                max,
            })
        }
        _ => Ok(()),
    }
}

fn check_audio(output: &Path, options: &ConvertOptions) -> Result<(), audio::Refusal> {
    let Some(encoder) = audio::encoder(options.to, &options.audio) else {
        return Ok(());
    };
    let caps = encoder.caps();
    let codec = caps.codec.name;
    let output = output.display().to_string();
    let unsupported = |output, setting| audio::Refusal::QualityUnsupported {
        output,
        codec,
        setting,
    };
    match (options.audio.quality, caps.quality.bitrate_kbps) {
        (Some(Quality::Preset(_)), _) if !caps.quality.presets => {
            return Err(unsupported(output, "quality preset"));
        }
        (Some(Quality::Bitrate(_)), None) => return Err(unsupported(output, "bitrate")),
        (Some(Quality::Bitrate(kbps)), Some((min, max))) if !(min..=max).contains(&kbps) => {
            return Err(audio::Refusal::BitrateRange {
                output,
                kbps,
                min,
                max,
            });
        }
        _ => {}
    }
    match options.audio.sample_rate {
        Some(rate) if !caps.sample_rates.holds(rate) => Err(audio::Refusal::TargetSampleRate {
            output,
            codec,
            rate,
            held: caps.sample_rates.describe(),
        }),
        _ => Ok(()),
    }
}
