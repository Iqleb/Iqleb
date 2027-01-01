use std::cell::Cell;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, TrySendError};
use std::sync::Mutex;

use iqleb_image::DecodedImage;

use crate::cancel;
use crate::format::{Family, InputFormat, OutputFormat, SheetSelector};
use crate::{Detail, IqlebError, Note, NoteDetail, NoteKind, Ours};

type Frame = (
    PathBuf,
    usize,
    Result<DecodedImage, iqleb_image::ImageError>,
);

thread_local! {
    static FRAME: Cell<Option<Frame>> = const { Cell::new(None) };
}

pub fn map_frames<'a, T: Sync, R: Send>(
    items: &'a [T],
    jobs: usize,
    input: impl Fn(&'a T) -> Option<&'a Path>,
    work: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    bind_decode_budget();
    let mut units: Vec<(Range<usize>, Option<&Path>)> = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let animation = input(item).filter(|path| {
            matches!(
                InputFormat::from_path(path),
                Ok(InputFormat::Gif
                    | InputFormat::Png
                    | InputFormat::Webp
                    | InputFormat::Tiff
                    | InputFormat::Ico
                    | InputFormat::Icns)
            )
        });
        match units.last_mut() {
            Some((range, last)) if animation.is_some() && *last == animation => range.end += 1,
            _ => units.push((index..index + 1, animation)),
        }
    }
    let jobs = units
        .iter()
        .filter(|(range, _)| jobs > 1 && range.len() > 1)
        .filter_map(|(_, path)| *path)
        .map(iqleb_image::frame_decode_concurrency)
        .fold(jobs, usize::min);
    let slots: Vec<Mutex<Option<R>>> = items.iter().map(|_| Mutex::new(None)).collect();
    let run = |index: usize, frame: Option<Frame>| {
        FRAME.set(frame);
        let result = work(&items[index]);
        FRAME.take();
        *slots[index].lock().unwrap() = Some(result);
    };
    let (sender, receiver) = mpsc::sync_channel::<(usize, Frame)>(0);
    let claims = Mutex::new((units.into_iter(), Some(sender)));
    let claim = || {
        let mut claims = claims.lock().unwrap();
        let claim = claims.0.next().zip(claims.1.clone());
        if claim.is_none() {
            claims.1 = None;
        }
        claim
    };
    let receiver = Mutex::new(receiver);
    let workers = vec![(); jobs.clamp(1, items.len().max(1))];
    crate::map_conversions(&workers, jobs, |_| {
        while let Some(((range, animation), sender)) = claim() {
            let Some(path) = animation.filter(|_| range.len() > 1) else {
                range.for_each(|index| run(index, None));
                continue;
            };
            let mut indices = range.clone();
            let _ = iqleb_image::decode_frames(path, |image| {
                let Some(index) = indices.next() else {
                    return false;
                };
                let frame = (path.to_path_buf(), index - range.start, image);
                if let Err(TrySendError::Full((index, frame))) = sender.try_send((index, frame)) {
                    run(index, Some(frame));
                }
                true
            });
            indices.for_each(|index| run(index, None));
        }
        loop {
            let Ok((index, frame)) = receiver.lock().unwrap().recv() else {
                break;
            };
            run(index, Some(frame));
        }
    });
    slots
        .into_iter()
        .map(|slot| slot.into_inner().unwrap().unwrap())
        .collect()
}

fn decode_recovered(input: &Path, output: &Path, index: usize) -> Result<DecodedImage, IqlebError> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _recovered = crate::panic_scope::enter();
        iqleb_image::decode_frame(input, index).map_err(|e| map_error(input, output, e))
    }))
    .unwrap_or_else(|_| {
        Err(IqlebError::ReadFailed {
            path: input.display().to_string(),
            detail: damaged("the image decoder stopped on a damaged file".to_string()),
        })
    })
}

pub(crate) fn decode_frame(
    input: &Path,
    output: &Path,
    index: usize,
) -> Result<DecodedImage, IqlebError> {
    match FRAME.take() {
        Some((path, supplied, image)) if path == input && supplied == index => {
            image.map_err(|e| map_error(input, output, e))
        }
        _ => {
            #[cfg(test)]
            STANDALONE_DECODES.set(STANDALONE_DECODES.get() + 1);
            decode_recovered(input, output, index)
        }
    }
}

#[cfg(test)]
thread_local! {
    static HEADER_READS: Cell<usize> = const { Cell::new(0) };
    static STANDALONE_DECODES: Cell<usize> = const { Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn supply(path: &Path, image: DecodedImage) {
    FRAME.set(Some((path.to_path_buf(), 0, Ok(image))));
}

pub(crate) fn bind_decode_budget() {
    static BOUND: std::sync::Once = std::sync::Once::new();
    BOUND.call_once(|| {
        iqleb_image::set_memory_budget_source(decode_budget);
        iqleb_image::set_address_space_source(address_space_share);
        iqleb_image::set_total_budget_source(total_budget);
        iqleb_image::set_concurrent_files_source(concurrent_files);
        iqleb_image::set_advised_files_source(advised_files);
        iqleb_image::set_encode_target_source(encode_target);
        iqleb_image::set_charge_source(charge_source);
    });
}

fn address_space_share() -> Option<u64> {
    crate::address_space::limit().map(|limit| limit / concurrent_files())
}

fn concurrent_files() -> u64 {
    u64::try_from(crate::convert::resources::concurrent_files()).unwrap_or(u64::MAX)
}

fn advised_files(share: u64) -> u64 {
    let share = usize::try_from(share).unwrap_or(usize::MAX);
    u64::try_from(crate::convert::resources::advised_files(share)).unwrap_or(u64::MAX)
}

fn encode_target() -> Option<iqleb_image::EncodeFormat> {
    crate::convert::resources::current()
        .map(|allocation| allocation.to)
        .filter(|to| {
            matches!(
                to,
                OutputFormat::Png | OutputFormat::Bmp | OutputFormat::Tiff | OutputFormat::Webp
            )
        })
        .map(encode_format)
}

fn charge_source(bytes: u64) -> Result<(), iqleb_image::ChargeShortfall> {
    let budget = crate::read::guard::Budget::new(Path::new(""), decode_budget());
    match budget.shortfall(bytes) {
        None => Ok(()),
        Some((required, limit)) => Err(iqleb_image::ChargeShortfall { required, limit }),
    }
}

fn total_budget() -> u64 {
    u64::try_from(crate::convert::resources::memory_budget()).unwrap_or(u64::MAX)
}

fn decode_budget() -> u64 {
    u64::try_from(crate::convert::resources::unbound_memory_share()).unwrap_or(u64::MAX)
}

pub(crate) fn header_size(
    input: &Path,
) -> Result<iqleb_image::ImageHeader, iqleb_image::ImageError> {
    bind_decode_budget();
    let supplied = FRAME.take();
    let size = match &supplied {
        Some((path, _, Ok(image))) if path == input => Some(iqleb_image::ImageHeader {
            width: image.width(),
            height: image.height(),
            reoriented: false,
        }),
        _ => None,
    };
    FRAME.set(supplied);
    if let Some(header) = size {
        return Ok(header);
    }
    #[cfg(test)]
    HEADER_READS.set(HEADER_READS.get() + 1);
    iqleb_image::read_header_from_path(input)
}

pub const THUMBNAIL_MAX_SIDE: u32 = 512;

pub fn frame_count(input: &Path) -> Result<usize, IqlebError> {
    require_image(input)?;
    iqleb_image::frame_count(input).map_err(|e| map_error(input, input, e))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct IconFit {
    pub width: u32,
    pub height: u32,
    pub ico: bool,
    pub icns: bool,
}

pub fn icon_fit(input: &Path) -> Option<IconFit> {
    require_image(input).ok()?;
    let header = header_size(input).ok()?;
    let fits =
        |format| iqleb_image::check_target_dimensions(format, header.width, header.height).is_ok();
    Some(IconFit {
        width: header.width,
        height: header.height,
        ico: fits(iqleb_image::EncodeFormat::Ico),
        icns: fits(iqleb_image::EncodeFormat::Icns),
    })
}

pub fn image_thumbnail(input: &Path) -> Result<Vec<u8>, IqlebError> {
    image_frame_thumbnail(input, 0)
}

pub fn image_frame_thumbnail(input: &Path, frame: usize) -> Result<Vec<u8>, IqlebError> {
    require_image(input)?;
    bind_decode_budget();
    let image = decode_recovered(input, input, frame)?;
    iqleb_image::encode_to_memory(
        iqleb_image::EncodeFormat::Png,
        &image.thumbnail(THUMBNAIL_MAX_SIDE),
        iqleb_image::ImageOptions::default(),
    )
    .map_err(|e| map_error(input, input, e))
}

fn require_image(input: &Path) -> Result<(), IqlebError> {
    let format = InputFormat::from_path(input)?;
    if format.family() != Family::Image {
        return Err(IqlebError::UnsupportedConversion {
            from: format,
            to: OutputFormat::Png,
        });
    }
    Ok(())
}

pub(crate) fn frame_selection(
    input: &Path,
    output: &Path,
    sheet: Option<&SheetSelector>,
) -> Result<(usize, Vec<Note>), IqlebError> {
    match sheet {
        Some(SheetSelector::Index(i) | SheetSelector::Numeric { index: i, .. }) => {
            Ok((*i, Vec::new()))
        }
        Some(SheetSelector::Name(name)) => Err(IqlebError::InvalidPageSelector {
            given: name.clone(),
        }),
        None | Some(SheetSelector::All) => {
            let count = iqleb_image::frame_count(input).map_err(|e| map_error(input, output, e))?;
            let notes = if count > 1 {
                vec![Note::new(
                    format!(
                        "'{}' holds {count} frames; converted the first. Another frame can be \
                         chosen by number (--page N for one of them or --page all for every \
                         frame on the command line).",
                        input.display()
                    ),
                    NoteDetail {
                        count: Some(count as u64),
                        ..NoteDetail::new(NoteKind::FrameChosen)
                    },
                )]
            } else {
                Vec::new()
            };
            Ok((0, notes))
        }
    }
}

fn needs_memory(path: String, detail: iqleb_image::ImageMemoryDetail) -> IqlebError {
    if let iqleb_image::ImageMemoryDetail::Charged {
        stage,
        required,
        limit,
    } = &detail
    {
        return crate::convert::admission::too_large(
            Path::new(&path),
            stage,
            usize::try_from(*required).unwrap_or(usize::MAX),
            usize::try_from(*limit).unwrap_or(usize::MAX),
        );
    }
    IqlebError::NeedsMemory {
        path,
        detail: match detail {
            iqleb_image::ImageMemoryDetail::HeaderTooBig {
                width,
                height,
                size,
                limit,
            } => Detail::ours(Ours::ImageHeaderTooBig {
                width,
                height,
                size,
                limit,
            }),
            iqleb_image::ImageMemoryDetail::DecoderLimits {
                max_dimension,
                max_alloc,
                message,
            } => Detail::ours(Ours::ImageDecoderLimits {
                max_dimension,
                max_alloc,
                message,
            }),
            layers @ (iqleb_image::ImageMemoryDetail::SvgLayersTooBig { .. }
            | iqleb_image::ImageMemoryDetail::Charged { .. }) => Detail::image_refused(layers),
        },
    }
}

pub(crate) fn check_target_dimensions(
    input: &Path,
    output: &Path,
    to: OutputFormat,
) -> Result<(), IqlebError> {
    let format = encode_format(to);
    if !format.restricts_size() {
        return Ok(());
    }
    let header = header_size(input).map_err(|e| map_error(input, output, e))?;
    iqleb_image::check_target_dimensions(format, header.width, header.height)
        .map_err(|e| map_error(input, output, e))
}

pub(crate) fn decode_svg(
    input: &Path,
    output: &Path,
    size: Option<iqleb_image::SvgSize>,
    cancellation: &crate::cancel::ConversionCancellation,
) -> Result<DecodedImage, IqlebError> {
    bind_decode_budget();
    iqleb_image::decode_svg_sized_cancellable(input, size, || cancellation.is_cancelled())
        .map_err(|e| map_error(input, output, e))
}

pub(crate) fn svg_picture(
    input: &Path,
    output: &Path,
    size: Option<iqleb_image::SvgSize>,
    cancellation: &crate::cancel::ConversionCancellation,
) -> Result<iqleb_image::SvgPicture, IqlebError> {
    bind_decode_budget();
    iqleb_image::svg_picture_sized(input, size, &|| cancellation.is_cancelled())
        .map_err(|e| map_error(input, output, e))
}

pub(crate) fn svg_whole_picture_note(reason: iqleb_image::PictureReason) -> Note {
    Note::new(
        format!(
            "The SVG was drawn as one picture, not as vector drawing, because {}.",
            reason.label()
        ),
        NoteDetail {
            key: Some("picture".to_string()),
            count: Some(1),
            ..NoteDetail::new(NoteKind::SvgRasterisedInPlace)
        },
    )
}

pub(crate) fn svg_rasterised_note(parts: &[iqleb_image::RasterKind]) -> Option<Note> {
    let mut kinds = parts.to_vec();
    kinds.sort();
    kinds.dedup();
    if kinds.is_empty() {
        return None;
    }
    let labels: Vec<&str> = kinds.iter().map(|kind| kind.label()).collect();
    let (count, verb, noun, pronoun) = match parts.len() {
        1 => ("1 part".to_string(), "was", "a picture", "it"),
        many => (format!("{many} parts"), "were", "pictures", "them"),
    };
    Some(Note::new(
        format!(
            "{count} of the SVG ({}) {verb} drawn as {noun} inside the vector page; PDF cannot draw {pronoun} exactly.",
            labels.join(", ")
        ),
        NoteDetail {
            key: Some(
                kinds
                    .iter()
                    .map(|kind| format!("{kind:?}").to_lowercase())
                    .collect::<Vec<_>>()
                    .join(","),
            ),
            count: Some(parts.len() as u64),
            ..NoteDetail::new(NoteKind::SvgRasterisedInPlace)
        },
    ))
}

pub(crate) fn svg_note(image: &DecodedImage) -> Option<Note> {
    svg_ignored_note(image.svg_ignored())
}

pub(crate) fn svg_ignored_note(ignored: &[iqleb_image::SvgIgnored]) -> Option<Note> {
    if ignored.is_empty() {
        return None;
    }
    let labels: Vec<&str> = ignored.iter().map(|feature| feature.label()).collect();
    Some(Note::new(
        format!(
            "The SVG held {}; Iqleb draws a static picture, so they were not run or drawn.",
            labels.join(", ")
        ),
        NoteDetail {
            count: Some(labels.len() as u64),
            ..NoteDetail::new(NoteKind::SvgFeaturesIgnored)
        },
    ))
}

pub(crate) fn colour_mode_note(image: &DecodedImage) -> Option<Note> {
    let mode = image.converted_from()?;
    Some(Note::new(
        format!(
            "Converted the {mode} picture to RGB with a fixed formula, without its colour profile; colours may differ from Photoshop's."
        ),
        NoteDetail::new(NoteKind::ColorModeConverted),
    ))
}

pub(crate) fn gif_bytes_note(image: &DecodedImage) -> Option<Note> {
    let count = image.skipped_gif_bytes();
    if count == 0 {
        return None;
    }
    let (noun, verb) = if count == 1 {
        ("byte", "was")
    } else {
        ("bytes", "were")
    };
    Some(Note::new(
        format!(
            "{count} stray {noun} between GIF blocks {verb} skipped; the file may be damaged and frames may be missing."
        ),
        NoteDetail {
            count: Some(count),
            ..NoteDetail::new(NoteKind::GifBytesSkipped)
        },
    ))
}

pub(crate) fn camera_data_note(held: bool) -> Option<Note> {
    held.then(|| {
        Note::new(
            "EXIF data, such as camera, date and place, is not carried into the output.",
            NoteDetail::new(NoteKind::CameraDataNotCarried),
        )
    })
}

pub(crate) fn raw_preview_notes(image: &DecodedImage) -> Vec<Note> {
    let Some(preview) = image.raw_preview() else {
        return Vec::new();
    };
    let mut notes = vec![Note::new(
        "Read the camera's embedded preview, not the sensor data; no demosaic or colour processing by Iqleb.",
        NoteDetail::new(NoteKind::RawPreviewOnly),
    )];
    if preview.untagged_colour() {
        notes.push(Note::new(
            "The preview declares a colour space other than sRGB (such as Adobe RGB) but carries no colour profile, so its pixels were carried unchanged and may look muted in viewers that assume sRGB.",
            NoteDetail::new(NoteKind::RawPreviewColourUntagged),
        ));
    }
    notes
}

pub(crate) fn flattening_note(to: OutputFormat, image: &DecodedImage) -> Option<Note> {
    let message = match to {
        OutputFormat::Jpeg if image.has_transparency() => {
            "Flattened transparency onto a white background — JPEG can't store transparent pixels."
        }
        OutputFormat::Gif if image.has_partial_transparency() => {
            "Flattened partial transparency onto a white background — GIF keeps only fully transparent or fully opaque pixels."
        }
        _ => return None,
    };
    Some(Note::new(
        message,
        NoteDetail::new(NoteKind::TransparencyFlattened),
    ))
}

pub(crate) fn profile_note(input: &Path, to: OutputFormat, image: &DecodedImage) -> Option<Note> {
    let dropped = if image.icc_profile().is_some() {
        iqleb_image::profile_dropped(encode_format(to), image)
    } else {
        iqleb_image::png_colour_tag_changes_reading(input)
    };
    dropped.then(|| {
        Note::new(
            "Colour profile dropped; colours may shift.",
            NoteDetail::new(NoteKind::ColorProfileDropped),
        )
    })
}

fn damaged(message: String) -> Detail {
    Detail::ours(Ours::ImageDamaged { message })
}

pub(crate) fn map_error(input: &Path, output: &Path, error: iqleb_image::ImageError) -> IqlebError {
    use iqleb_image::ImageError;
    let invalid = |path: String, format: &'static str, source| IqlebError::InvalidData {
        path,
        expected: Detail::name(format),
        detail: match iqleb_image::checksum_mismatch_chunk(&source) {
            Some(chunk) => Detail::ours(Ours::ImageChunkChecksum { chunk }),
            None if iqleb_image::own_io_text(&source).is_some() => {
                damaged(iqleb_image::decode_failure_text(&source))
            }
            None if iqleb_image::is_read_failure(&source) => {
                Detail::foreign(iqleb_image::decode_failure_text(&source))
            }
            None => damaged(iqleb_image::damaged_text(format, &source)),
        },
    };
    match error {
        ImageError::UnsupportedInput { path, supported: _ } => {
            IqlebError::UnsupportedInputFormat(iqleb_formats::UnsupportedInputFormat { path })
        }
        ImageError::InvalidImage {
            path,
            format,
            source,
        } => invalid(path, format, source),
        ImageError::WrongExtension {
            path,
            expected,
            actual,
            extension,
        } => IqlebError::InvalidData {
            path,
            expected: Detail::name(expected),
            detail: Detail::ours(Ours::ImageHoldsOtherFormat {
                actual: actual.to_string(),
                extension: extension.to_string(),
            }),
        },
        ImageError::InvalidImageData { format, source } => {
            invalid(input.display().to_string(), format, source)
        }
        ImageError::UnsupportedJpegVariant { path, variant } => IqlebError::ReadFailed {
            path,
            detail: Detail::ours(Ours::JpegVariantUnsupported { variant }),
        },
        ImageError::UnsupportedBmpVariant { path, variant } => IqlebError::ReadFailed {
            path,
            detail: Detail::ours(Ours::BmpVariantUnsupported { variant }),
        },
        ImageError::UnsupportedTiffPage {
            path,
            page,
            variant,
        } => IqlebError::ReadFailed {
            path,
            detail: Detail::ours(Ours::TiffPageUnsupported { page, variant }),
        },
        ImageError::InvalidSvg { path, reason } => IqlebError::InvalidData {
            path,
            expected: Detail::name("SVG"),
            detail: Detail::image_refused(reason),
        },
        ImageError::InvalidSvgParse { path, reason } => IqlebError::InvalidData {
            path,
            expected: Detail::name("SVG"),
            detail: Detail::foreign(reason),
        },
        ImageError::UnsupportedSvg { path, reason }
        | ImageError::UnsupportedPsd { path, reason }
        | ImageError::UnsupportedRaw { path, reason } => IqlebError::ReadFailed {
            path,
            detail: Detail::image_refused(reason),
        },
        ImageError::InvalidPsd { path, reason } | ImageError::InvalidPsdRead { path, reason } => {
            IqlebError::InvalidData {
                path,
                expected: Detail::name("PSD"),
                detail: Detail::image_refused(reason),
            }
        }
        ImageError::InvalidRaw { path, reason } => IqlebError::InvalidData {
            path,
            expected: Detail::name("camera RAW"),
            detail: Detail::image_refused(reason),
        },
        ImageError::DecodeCancelled => crate::cancel::cancelled(input, cancel::DECODE),
        ImageError::Read { path, source } => IqlebError::Io { path, source },
        ImageError::Write { path, source } => IqlebError::WriteFailed {
            path,
            detail: Detail::foreign(source),
        },
        ImageError::EncodeFailed { format, source } => {
            match iqleb_image::os_failure_text(&source) {
                Some(system) => IqlebError::write_foreign(output, system),
                None => IqlebError::WriteFailed {
                    path: output.display().to_string(),
                    detail: Detail::foreign(format!("{format}: {source}")),
                },
            }
        }
        ImageError::TargetDimensionsExceeded {
            format,
            limit,
            width,
            height,
        } => IqlebError::InvalidData {
            path: input.display().to_string(),
            expected: Detail::name(format!(
                "an image at most {} px wide and tall to write as {format}",
                iqleb_image::grouped(limit)
            )),
            detail: Detail::image_refused(format!("it is {width}×{height} px")),
        },
        ImageError::IconSizeNotAllowed {
            format,
            width,
            height,
            allowed,
        } => IqlebError::InvalidData {
            path: input.display().to_string(),
            expected: Detail::name(format!("an image of a size {format} can hold: {allowed}")),
            detail: Detail::image_refused(format!(
                "it is {width}×{height} px, and Iqleb doesn't resize"
            )),
        },
        ImageError::IconSizeRepeated {
            format,
            width,
            height,
        } => IqlebError::InvalidData {
            path: input.display().to_string(),
            expected: Detail::name(format!("images of different sizes for one {format} file")),
            detail: Detail::image_refused(format!("two images are both {width}×{height} px")),
        },
        error @ ImageError::IconTooManyImages { .. } => {
            IqlebError::write_image_refused(output, &error.to_string())
        }
        ImageError::InvalidQuality { given } => IqlebError::InvalidData {
            path: output.display().to_string(),
            expected: Detail::ours(Ours::QualityRange),
            detail: Detail::ours(Ours::QualityGiven {
                given: given.to_string(),
            }),
        },
        ImageError::InvalidPngPreset { given } => IqlebError::InvalidData {
            path: output.display().to_string(),
            expected: Detail::name("PNG preset ('default', 'fast', or 'best')"),
            detail: Detail::foreign(given),
        },
        ImageError::InvalidPixels { .. } => IqlebError::ReadFailed {
            path: input.display().to_string(),
            detail: Detail::ours(Ours::DecodedPixelBufferDimensions),
        },
        ImageError::NoLosslessMode { format, reason } => IqlebError::NoLosslessMode {
            format: format.to_string(),
            detail: match format {
                "JPEG" => Detail::ours(Ours::LosslessJpegIsLossy),
                "GIF" => Detail::ours(Ours::LosslessGifIsQuantized),
                _ => Detail::image_refused(reason),
            },
        },
        ImageError::LosslessColorUnsupported { format, color } => IqlebError::NoLosslessMode {
            format: format.to_string(),
            detail: Detail::ours(Ours::LosslessImageColorUnsupported {
                color: format!("{color:?}"),
            }),
        },
        ImageError::LosslessReducedOnRead { format, color } => IqlebError::NoLosslessMode {
            format: format.to_string(),
            detail: Detail::ours(Ours::LosslessApngReadAt8Bit {
                color: format!("{color:?}"),
            }),
        },
        ImageError::AxisTooLarge { path, axis, size } => {
            let (size, limit) = (
                iqleb_image::grouped(size),
                iqleb_image::grouped(iqleb_image::MAX_IMAGE_DIMENSION),
            );
            IqlebError::NeedsMemory {
                path,
                detail: Detail::ours(match axis {
                    iqleb_image::ImageAxis::Wide => Ours::ImageTooWide { size, limit },
                    iqleb_image::ImageAxis::Tall => Ours::ImageTooTall { size, limit },
                }),
            }
        }
        ImageError::EmptyAxis {
            path,
            format,
            width,
            height,
        } => IqlebError::InvalidData {
            path,
            expected: Detail::name(format),
            detail: damaged(iqleb_image::empty_axis_text(width, height)),
        },
        ImageError::NeedsMemory { path, detail } => needs_memory(path, detail),
        ImageError::EncodeNeedsMemory { detail } => {
            needs_memory(input.display().to_string(), detail)
        }
        ImageError::VerificationMismatch { level, detail } => IqlebError::VerifyImageMismatch {
            output: output.display().to_string(),
            level: level.to_string(),
            detail: Detail::image_refused(detail),
        },
        ImageError::VerificationCancelled => crate::cancel::cancelled(output, cancel::VERIFY),
        ImageError::EncodeCancelled => crate::cancel::cancelled(output, cancel::ENCODE),
        error @ (ImageError::InvalidMaxBytes
        | ImageError::MaxBytesNotJpeg { .. }
        | ImageError::MaxBytesUnattainable { .. }) => {
            IqlebError::write_image_refused(output, &error.to_string())
        }
        ImageError::FrameOutOfRange { path, index, count } => {
            IqlebError::FrameIndexOutOfRange { path, index, count }
        }
    }
}

pub fn max_bytes_needs_image(output: &Path) -> IqlebError {
    IqlebError::write_image_refused(
        output,
        "a maximum output size applies only to JPEG output from an image",
    )
}

pub(crate) fn svg_size_needs_svg(input: &Path) -> IqlebError {
    IqlebError::ReadFailed {
        path: input.display().to_string(),
        detail: Detail::image_refused("a raster size applies only to SVG input"),
    }
}

pub(crate) fn encode_format(to: OutputFormat) -> iqleb_image::EncodeFormat {
    match to {
        OutputFormat::Png => iqleb_image::EncodeFormat::Png,
        OutputFormat::Jpeg => iqleb_image::EncodeFormat::Jpeg,
        OutputFormat::Bmp => iqleb_image::EncodeFormat::Bmp,
        OutputFormat::Tiff => iqleb_image::EncodeFormat::Tiff,
        OutputFormat::Webp => iqleb_image::EncodeFormat::Webp,
        OutputFormat::Gif => iqleb_image::EncodeFormat::Gif,
        OutputFormat::Tga => iqleb_image::EncodeFormat::Tga,
        OutputFormat::Pnm => iqleb_image::EncodeFormat::Pnm,
        OutputFormat::Qoi => iqleb_image::EncodeFormat::Qoi,
        OutputFormat::Ico => iqleb_image::EncodeFormat::Ico,
        OutputFormat::Icns => iqleb_image::EncodeFormat::Icns,
        OutputFormat::Parquet
        | OutputFormat::Arrow
        | OutputFormat::Csv
        | OutputFormat::Tsv
        | OutputFormat::Psv
        | OutputFormat::DelimitedText
        | OutputFormat::Json
        | OutputFormat::Jsonl
        | OutputFormat::Msgpack
        | OutputFormat::Bson
        | OutputFormat::Cbor
        | OutputFormat::Xlsx
        | OutputFormat::Ods
        | OutputFormat::Geojson
        | OutputFormat::Gpx
        | OutputFormat::Kml
        | OutputFormat::Kmz
        | OutputFormat::Docx
        | OutputFormat::Markdown
        | OutputFormat::PlainText
        | OutputFormat::Html
        | OutputFormat::Epub
        | OutputFormat::Pptx
        | OutputFormat::Odt
        | OutputFormat::Wav
        | OutputFormat::Aiff
        | OutputFormat::Flac
        | OutputFormat::M4a
        | OutputFormat::Caf
        | OutputFormat::Au
        | OutputFormat::Srt
        | OutputFormat::Vtt
        | OutputFormat::Ass
        | OutputFormat::Ssa
        | OutputFormat::Ttml
        | OutputFormat::Sbv
        | OutputFormat::MicroDvd
        | OutputFormat::Lrc
        | OutputFormat::Zip
        | OutputFormat::Tar
        | OutputFormat::TarGz
        | OutputFormat::Gz
        | OutputFormat::TarZst
        | OutputFormat::TarXz
        | OutputFormat::TarBz2
        | OutputFormat::Zst
        | OutputFormat::Xz
        | OutputFormat::Bz2
        | OutputFormat::Lz4
        | OutputFormat::SevenZ
        | OutputFormat::Mp4
        | OutputFormat::Mov
        | OutputFormat::Mkv
        | OutputFormat::Webm
        | OutputFormat::ThreeGp
        | OutputFormat::ThreeG2
        | OutputFormat::M4v
        | OutputFormat::Ttf
        | OutputFormat::Otf
        | OutputFormat::Woff
        | OutputFormat::Woff2
        | OutputFormat::Stl
        | OutputFormat::Obj
        | OutputFormat::Ply
        | OutputFormat::Pdf => {
            unreachable!("image encode_format called with a non-image output")
        }
    }
}

#[cfg(test)]
#[path = "../../iqleb-image/tests/support/animation_fixtures.rs"]
#[allow(dead_code)]
mod animation_fixtures;

#[cfg(test)]
mod own_text_tests;

#[cfg(test)]
mod read_failure_tests;

#[cfg(test)]
mod tests;
