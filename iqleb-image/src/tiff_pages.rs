//! Multi-page TIFF traversal without duplicating TIFF pixel conversion.

use std::collections::HashSet;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use image::metadata::Orientation;
use image::{ImageFormat, ImageReader};
use tiff::decoder::Decoder;
use tiff::tags::Tag;
use tiff::TiffError;

use crate::guard;
use crate::{DecodedImage, ImageError, ImageHeader, ImageMemoryDetail};

mod chunk_work;
mod direct;
mod errors;
mod ifd;
mod layouts;
mod lossless_jpeg;
mod lossless_page;
mod page_reader;
mod page_work;
mod shared_file;
mod summary;

pub(crate) use chunk_work::jpeg_data_error;
use chunk_work::{jpeg_chunks, note_read};
use direct::{decode_direct, direct_layout, working_bytes, Direct};
pub(crate) use errors::memory_error;
use errors::{invalid_tiff, map_image_error, page_error, tiff_error};
use ifd::Layout;
pub(crate) use layouts::page_layouts;
pub(crate) use lossless_page::in_memory as lossless_in_memory;
use page_reader::TiffPageReader;
use page_work::{note_output, uncounted, Metered, PageWork};
use shared_file::SharedFile;
pub(crate) use summary::summary;

pub(crate) fn page_count(path: &Path) -> Result<usize, ImageError> {
    match walk(path, |_, _| None::<()>)? {
        Ok(()) => unreachable!("a page count visits every page"),
        Err(count) => Ok(count),
    }
}

pub(crate) fn header(path: &Path) -> Result<ImageHeader, ImageError> {
    let found = walk(path, |_, page| {
        let (locator, _) = page.ok()?;
        Some(
            locator
                .dimensions()
                .map_err(tiff_error(path, 1))
                .and_then(|(width, height)| {
                    Ok(ImageHeader {
                        width,
                        height,
                        reoriented: page_orientation(locator, path, 1)?
                            != Orientation::NoTransforms,
                    })
                }),
        )
    })?;
    found.unwrap_or_else(|_| unreachable!("a walk without a decodable page fails first"))
}

pub(crate) fn page_resolution(path: &Path, index: usize) -> Option<crate::Resolution> {
    let found = walk(path, |seen, page| {
        (seen == index).then(|| locator_resolution(page.ok()?.0))
    });
    found.ok()?.ok()?
}

fn locator_resolution<R: Read + Seek>(locator: &mut Decoder<R>) -> Option<crate::Resolution> {
    let x = rational_tag(locator, Tag::XResolution)?;
    let y = rational_tag(locator, Tag::YResolution)?;
    let unit = locator
        .find_tag_unsigned::<u16>(Tag::ResolutionUnit)
        .ok()?
        .unwrap_or(2);
    crate::resolution::tiff_unit_resolution(x, y, unit)
}

fn rational_tag<R: Read + Seek>(locator: &mut Decoder<R>, tag: Tag) -> Option<f64> {
    match locator.find_tag(tag).ok()?? {
        tiff::decoder::ifd::Value::Rational(n, d) if d != 0 => Some(f64::from(n) / f64::from(d)),
        _ => None,
    }
}

pub(crate) fn page_frame(path: &Path, index: usize) -> Result<crate::PageFrame, ImageError> {
    let found = walk(path, |seen, page| {
        (seen == index).then(|| {
            page.and_then(|(locator, _)| {
                let size = locator.dimensions().map_err(tiff_error(path, index + 1))?;
                let orientation = page_orientation(locator, path, index + 1)?;
                Ok(crate::PageFrame::oriented(
                    size,
                    locator_resolution(locator),
                    orientation,
                ))
            })
        })
    })?;
    found.unwrap_or_else(|count| {
        Err(ImageError::FrameOutOfRange {
            path: path.display().to_string(),
            index,
            count,
        })
    })
}

pub(crate) fn decode_page(path: &Path, index: usize) -> Result<DecodedImage, ImageError> {
    let found = walk(path, |seen, page| {
        (seen == index).then(|| {
            page.and_then(|(locator, offset)| decode_current(path, locator, offset, index + 1))
        })
    })?;
    found.unwrap_or_else(|count| {
        Err(ImageError::FrameOutOfRange {
            path: path.display().to_string(),
            index,
            count,
        })
    })
}

pub(crate) fn decode_pages(
    path: &Path,
    mut each: impl FnMut(Result<DecodedImage, ImageError>) -> bool,
) -> Result<(), ImageError> {
    walk_pages(path, PastBound::RefuseEachPage, |seen, page| {
        let image =
            page.and_then(|(locator, offset)| decode_current(path, locator, offset, seen + 1));
        (!uncounted(|| each(image))).then_some(())
    })
    .map(drop)
}

type Locator = Decoder<BufReader<TiffPageReader<SharedFile>>>;

struct Chain {
    file: SharedFile,
    layout: Layout,
    length: u64,
    offset: u64,
    visited: HashSet<u64>,
}

impl Chain {
    fn open(path: &Path) -> Result<Self, ImageError> {
        let display = path.display().to_string();
        let file = open_unmetered(path).map_err(|source| ImageError::Read {
            path: display.clone(),
            source,
        })?;
        let mut file = SharedFile::new(file);
        let layout = Layout::read(&mut file).map_err(|source| map_image_error(&display, source))?;
        let length = file
            .seek(SeekFrom::End(0))
            .map_err(|source| ImageError::Read {
                path: display,
                source,
            })?;
        Ok(Self {
            file,
            offset: layout.first_ifd,
            visited: HashSet::from([layout.first_ifd]),
            layout,
            length,
        })
    }

    fn duplicate_tag(&mut self) -> Option<u16> {
        self.layout
            .duplicate_tag(&mut self.file, self.offset)
            .ok()
            .flatten()
    }

    fn advance(&mut self) -> bool {
        match self.layout.next_ifd(&mut self.file, self.offset) {
            Ok(next) if next != 0 && next < self.length && self.visited.insert(next) => {
                self.offset = next;
                true
            }
            _ => false,
        }
    }
}

#[derive(PartialEq)]
enum PastBound {
    RefuseFile,
    RefuseEachPage,
}

fn walk<T>(
    path: &Path,
    visit: impl FnMut(usize, Result<(&mut Locator, u64), ImageError>) -> Option<T>,
) -> Result<Result<T, usize>, ImageError> {
    walk_pages(path, PastBound::RefuseFile, visit)
}

fn walk_pages<T>(
    path: &Path,
    past_bound: PastBound,
    mut visit: impl FnMut(usize, Result<(&mut Locator, u64), ImageError>) -> Option<T>,
) -> Result<Result<T, usize>, ImageError> {
    let mut chain = Chain::open(path)?;
    let mut work = PageWork::new(chain.length);
    let mut leading: Vec<ImageError> = Vec::new();
    let mut decodable = false;
    let mut seen = 0;
    loop {
        let page = seen + 1;
        let offset = chain.offset;
        if let Err(refusal) = work.admit(path) {
            if past_bound == PastBound::RefuseFile {
                return Err(refusal);
            }
            let earlier = leading.into_iter().enumerate();
            for (index, error) in earlier {
                if let Some(found) = visit(index, Err(error)) {
                    return Ok(Ok(found));
                }
            }
            return Ok(refuse_from(path, &mut chain, seen, visit));
        }
        let reader = open_page(path, chain.file.clone(), offset)?;
        let opened = Decoder::new(BufReader::new(reader));
        let duplicate = chain.duplicate_tag();
        let step = match (opened, duplicate) {
            (Ok(_), Some(tag)) => {
                let error = duplicate_tag_error(path, tag);
                if decodable {
                    visit(seen, Err(error))
                } else {
                    leading.push(error);
                    None
                }
            }
            (Ok(mut locator), None) => {
                check_page(path, &mut locator, page)?;
                decodable = true;
                for (index, error) in leading.drain(..).enumerate() {
                    if let Some(found) = visit(index, Err(error)) {
                        return Ok(Ok(found));
                    }
                }
                visit(seen, Ok((&mut locator, offset)))
            }
            (Err(error), _) if refused(&error) => {
                let error = tiff_error(path, page)(error);
                if decodable {
                    visit(seen, Err(error))
                } else {
                    leading.push(error);
                    None
                }
            }
            (Err(_), _) if decodable => {
                let damaged = ImageError::UnsupportedTiffPage {
                    path: path.display().to_string(),
                    page,
                    variant: "its directory is damaged or unreadable".to_string(),
                };
                return Ok(visit(seen, Err(damaged)).ok_or(page));
            }
            (Err(error), _) => return Err(tiff_error(path, page)(error)),
        };
        if let Some(found) = step {
            return Ok(Ok(found));
        }
        seen += 1;
        if !chain.advance() {
            return match leading.is_empty() {
                true => Ok(Err(seen)),
                false => Err(leading.swap_remove(0)),
            };
        }
    }
}

fn refuse_from<T>(
    path: &Path,
    chain: &mut Chain,
    mut seen: usize,
    mut visit: impl FnMut(usize, Result<(&mut Locator, u64), ImageError>) -> Option<T>,
) -> Result<T, usize> {
    loop {
        if let Some(found) = visit(seen, Err(page_work::refusal(path))) {
            return Ok(found);
        }
        seen += 1;
        if !chain.advance() {
            return Err(seen);
        }
    }
}

fn duplicate_tag_error(path: &Path, tag: u16) -> ImageError {
    invalid_tiff(
        &path.display().to_string(),
        crate::authored(
            image::ImageFormat::Tiff,
            format!("its directory lists tag {tag} twice"),
        ),
    )
}

fn refused(error: &TiffError) -> bool {
    matches!(
        error,
        TiffError::UnsupportedError(_)
            | TiffError::FormatError(tiff::TiffFormatError::StripTileTagConflict)
    )
}

fn page_orientation<R: Read + Seek>(
    decoder: &mut Decoder<R>,
    path: &Path,
    page: usize,
) -> Result<Orientation, ImageError> {
    Ok(decoder
        .find_tag(Tag::Orientation)
        .map_err(tiff_error(path, page))?
        .and_then(|value| Orientation::from_exif(value.into_u16().ok()?.min(255) as u8))
        .unwrap_or(Orientation::NoTransforms))
}

fn check_page<R: Read + Seek>(
    path: &Path,
    locator: &mut Decoder<R>,
    page: usize,
) -> Result<(), ImageError> {
    let display = path.display().to_string();
    let (width, height) = locator.dimensions().map_err(tiff_error(path, page))?;
    guard::check_dimensions(&display, width, height)
}

#[cfg(test)]
thread_local! {
    static DECODED_PAGES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static OPENED_FILES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static FILE_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn open_file(path: &Path) -> io::Result<Metered<File>> {
    open_unmetered(path).map(Metered::new)
}

fn open_unmetered(path: &Path) -> io::Result<File> {
    #[cfg(test)]
    OPENED_FILES.set(OPENED_FILES.get() + 1);
    File::open(path)
}

fn decode_current<R: Read + Seek>(
    path: &Path,
    locator: &mut Decoder<R>,
    offset: u64,
    page: usize,
) -> Result<DecodedImage, ImageError> {
    #[cfg(test)]
    DECODED_PAGES.set(DECODED_PAGES.get() + 1);
    let icc = icc_profile(locator);
    let camera_data = crate::raw_preview::CAMERA_DATA.iter().any(|tag| {
        locator
            .image_ifd()
            .directory()
            .contains(Tag::from_u16_exhaustive(*tag))
    });
    if let Some(variant) = sparse_chunk(locator).map_err(tiff_error(path, page))? {
        return Err(ImageError::UnsupportedTiffPage {
            path: path.display().to_string(),
            page,
            variant,
        });
    }
    let reversed = lsb_first_ranges(locator).map_err(tiff_error(path, page))?;
    if let Some(variant) =
        unsupported_jpeg_frame(locator, || open_file(path)).map_err(tiff_error(path, page))?
    {
        return Err(ImageError::UnsupportedTiffPage {
            path: path.display().to_string(),
            page,
            variant,
        });
    }
    if multi_scan_jpeg(locator, || open_file(path)).map_err(tiff_error(path, page))? {
        return Err(ImageError::UnsupportedTiffPage {
            path: path.display().to_string(),
            page,
            variant: MULTI_SCAN_JPEG.to_string(),
        });
    }
    if old_style_jpeg(locator).map_err(tiff_error(path, page))? {
        return Err(ImageError::UnsupportedTiffPage {
            path: path.display().to_string(),
            page,
            variant: OLD_STYLE_JPEG.to_string(),
        });
    }
    if old_style_lzw(locator, || open_file(path)).map_err(tiff_error(path, page))? {
        return Err(ImageError::UnsupportedTiffPage {
            path: path.display().to_string(),
            page,
            variant: OLD_STYLE_LZW.to_string(),
        });
    }
    if locator
        .find_tag_unsigned::<u16>(Tag::Compression)
        .map_err(tiff_error(path, page))?
        == Some(7)
        && strips_run_past_end(locator, path)
    {
        return Err(truncated_tiff(path));
    }
    let layout = match direct_layout(locator).map_err(tiff_error(path, page))? {
        Some(Direct::YCbCr { .. })
            if lossless_page::untransformed_rgb(locator, || open_file(path))
                .map_err(tiff_error(path, page))? =>
        {
            None
        }
        layout => layout,
    };
    let needed = match &layout {
        Some(layout) => working_bytes(locator, layout).ok().map(|bytes| (bytes, 0)),
        None => memory_need(locator),
    };
    let pixels = layout.is_none().then(|| pixel_layout(locator)).flatten();
    let image = match layout {
        Some(Direct::Refused(variant)) => Err(ImageError::UnsupportedTiffPage {
            path: path.display().to_string(),
            page,
            variant,
        }),
        Some(layout) => decode_direct(path, || open_file(path), offset, page, layout, reversed),
        None => decode_at(
            path,
            offset,
            reversed,
            &page_error(path, page, locator.colortype().ok()),
        ),
    }
    .map_err(|error| sized_refusal(cut_short(error, path, locator), needed, pixels))?;
    if let Some((decoded, largest_chunk)) = needed {
        guard::note_decode_charge(TIFF_STILL, decoded.saturating_add(largest_chunk));
    }
    let orientation = page_orientation(locator, path, page)?;
    let resolution = locator_resolution(locator).map(|found| found.oriented(orientation));
    note_output(image.inner().as_bytes().len() as u64);
    Ok(image
        .with_icc_profile(icc)
        .with_resolution(resolution)
        .with_camera_data(camera_data))
}

const TIFF_STILL: guard::Decoding = guard::Decoding::Still(Some(image::ImageFormat::Tiff));

fn pixel_layout<R: Read + Seek>(locator: &mut Decoder<R>) -> Option<(image::ColorType, u32, u32)> {
    let (width, height) = locator.dimensions().ok()?;
    let colour = match locator.colortype().ok()? {
        tiff::ColorType::Gray(8) => image::ColorType::L8,
        tiff::ColorType::Gray(16) => image::ColorType::L16,
        tiff::ColorType::GrayA(8) => image::ColorType::La8,
        tiff::ColorType::GrayA(16) => image::ColorType::La16,
        tiff::ColorType::RGB(8) => image::ColorType::Rgb8,
        tiff::ColorType::RGB(16) => image::ColorType::Rgb16,
        tiff::ColorType::RGBA(8) => image::ColorType::Rgba8,
        tiff::ColorType::RGBA(16) => image::ColorType::Rgba16,
        _ => return None,
    };
    Some((colour, width, height))
}

fn sized_refusal(
    error: ImageError,
    needed: Option<(u64, u64)>,
    pixels: Option<(image::ColorType, u32, u32)>,
) -> ImageError {
    match (error, needed) {
        (
            ImageError::NeedsMemory {
                path,
                detail: ImageMemoryDetail::DecoderLimits { .. },
            },
            Some((decoded, largest_chunk)),
        ) => ImageError::NeedsMemory {
            path,
            detail: guard::sized_limits_detail(
                TIFF_STILL,
                decoded.saturating_add(largest_chunk),
                "decoding this page",
                Some(decoded),
                pixels,
            ),
        },
        (error, _) => error,
    }
}

fn memory_need<R: Read + Seek>(locator: &mut Decoder<R>) -> Option<(u64, u64)> {
    let (width, height) = locator.dimensions().ok()?;
    let colour = locator.colortype().ok()?;
    let samples = match colour {
        tiff::ColorType::Gray(_) | tiff::ColorType::Palette(_) => 1,
        tiff::ColorType::GrayA(_) => 2,
        tiff::ColorType::RGB(_) | tiff::ColorType::YCbCr(_) | tiff::ColorType::Lab(_) => 3,
        tiff::ColorType::RGBA(_) | tiff::ColorType::CMYK(_) => 4,
        tiff::ColorType::CMYKA(_) => 5,
        tiff::ColorType::Multiband { num_samples, .. } => u64::from(num_samples),
        _ => 4,
    };
    let bytes_per_sample = u64::from(colour.bit_depth().max(8) / 8);
    let counts = if matches!(locator.find_tag(Tag::TileOffsets), Ok(Some(_))) {
        Tag::TileByteCounts
    } else {
        Tag::StripByteCounts
    };
    let largest_chunk = locator
        .get_tag_u64_vec(counts)
        .ok()?
        .into_iter()
        .max()
        .unwrap_or(0);
    let decoded = u64::from(width)
        .saturating_mul(u64::from(height))
        .saturating_mul(samples * bytes_per_sample);
    Some((decoded, largest_chunk))
}

fn cut_short<R: Read + Seek>(
    error: ImageError,
    path: &Path,
    locator: &mut Decoder<R>,
) -> ImageError {
    match &error {
        ImageError::InvalidImage {
            source: image::ImageError::IoError(source),
            ..
        } if source.kind() == io::ErrorKind::InvalidData && strips_run_past_end(locator, path) => {
            truncated_tiff(path)
        }
        _ => error,
    }
}

fn truncated_tiff(path: &Path) -> ImageError {
    invalid_tiff(
        &path.display().to_string(),
        image::ImageError::IoError(io::ErrorKind::UnexpectedEof.into()),
    )
}

fn strips_run_past_end<R: Read + Seek>(locator: &mut Decoder<R>, path: &Path) -> bool {
    let Ok(length) = std::fs::metadata(path).map(|metadata| metadata.len()) else {
        return false;
    };
    let (offsets, counts) = if matches!(locator.find_tag(Tag::TileOffsets), Ok(Some(_))) {
        (Tag::TileOffsets, Tag::TileByteCounts)
    } else {
        (Tag::StripOffsets, Tag::StripByteCounts)
    };
    let (Ok(offsets), Ok(counts)) = (
        locator.get_tag_u64_vec(offsets),
        locator.get_tag_u64_vec(counts),
    ) else {
        return false;
    };
    offsets
        .iter()
        .zip(&counts)
        .any(|(start, count)| start.saturating_add(*count) > length)
}

pub(crate) fn sparse_chunk<R: Read + Seek>(
    locator: &mut Decoder<R>,
) -> tiff::TiffResult<Option<String>> {
    let (kind, offsets, counts) = if locator.find_tag(Tag::TileOffsets)?.is_some() {
        ("tile", Tag::TileOffsets, Tag::TileByteCounts)
    } else {
        ("strip", Tag::StripOffsets, Tag::StripByteCounts)
    };
    let offsets = locator.get_tag_u64_vec(offsets)?;
    let counts = locator.get_tag_u64_vec(counts)?;
    Ok(offsets
        .iter()
        .enumerate()
        .find(|(index, start)| **start == 0 || counts.get(*index) == Some(&0))
        .map(|(index, _)| {
            format!(
                "{kind} {} of {} is sparse, with no data stored",
                index + 1,
                offsets.len()
            )
        }))
}

pub(crate) const MULTI_SCAN_JPEG: &str = "a multi-scan sequential JPEG is not supported";

pub(crate) fn multi_scan_jpeg<R: Read + Seek, S: Read + Seek>(
    locator: &mut Decoder<R>,
    open: impl FnOnce() -> io::Result<S>,
) -> tiff::TiffResult<bool> {
    if locator.find_tag_unsigned::<u16>(Tag::Compression)? != Some(7) {
        return Ok(false);
    }
    let mut source = BufReader::new(open()?);
    Ok(jpeg_chunks(locator, &mut source)?
        .into_iter()
        .any(|(start, count)| {
            if source.seek(SeekFrom::Start(start)).is_err() {
                return false;
            }
            let mut chunk = source.by_ref().take(count);
            let omits = crate::jpeg_segments::first_scan_omits_components(&mut chunk);
            note_read(count - chunk.limit());
            omits
        }))
}

pub(crate) fn unsupported_jpeg_frame<R: Read + Seek, S: Read + Seek>(
    locator: &mut Decoder<R>,
    open: impl FnOnce() -> io::Result<S>,
) -> tiff::TiffResult<Option<String>> {
    if locator.find_tag_unsigned::<u16>(Tag::Compression)? != Some(7) {
        return Ok(None);
    }
    let mut source = BufReader::new(open()?);
    Ok(jpeg_chunks(locator, &mut source)?
        .into_iter()
        .find_map(|(start, count)| {
            source.seek(SeekFrom::Start(start)).ok()?;
            let mut chunk = source.by_ref().take(count);
            let variant = crate::jpeg_segments::unsupported_frame(&mut chunk);
            note_read(count - chunk.limit());
            variant
        }))
}

pub(crate) fn ycbcr_in_memory<R: Read + Seek>(
    locator: &mut Decoder<R>,
    bytes: &[u8],
    source: &str,
) -> Option<Result<DecodedImage, ImageError>> {
    let open = || io::Result::Ok(io::Cursor::new(bytes));
    let layout = direct_layout(locator);
    if let Err(error) = layout {
        return Some(Err(tiff_error(Path::new(source), 1)(error)));
    }
    let layout = layout.ok().flatten()?;
    match layout {
        Direct::Refused(variant) => Some(Err(ImageError::UnsupportedTiffPage {
            path: source.to_string(),
            page: 1,
            variant,
        })),
        layout @ Direct::YCbCr { .. } => {
            let first_ifd = Layout::read(&mut open().ok()?).ok()?.first_ifd;
            Some(decode_direct(
                Path::new(source),
                open,
                first_ifd,
                1,
                layout,
                Vec::new(),
            ))
        }
        _ => None,
    }
}

pub(crate) fn trimmed_in_memory(bytes: &[u8]) -> Option<Vec<u8>> {
    ifd::trimmed_in_memory(bytes)
}

pub(crate) const OLD_STYLE_JPEG: &str = "old-style JPEG (compression 6)";

pub(crate) fn old_style_jpeg<R: Read + Seek>(locator: &mut Decoder<R>) -> tiff::TiffResult<bool> {
    Ok(locator.find_tag_unsigned::<u16>(Tag::Compression)? == Some(6))
}

pub(crate) const OLD_STYLE_LZW: &str = "old-style LZW";

pub(crate) fn old_style_lzw<R: Read + Seek, S: Read + Seek>(
    locator: &mut Decoder<R>,
    open: impl FnOnce() -> io::Result<S>,
) -> tiff::TiffResult<bool> {
    if locator.find_tag_unsigned::<u16>(Tag::Compression)? != Some(5) {
        return Ok(false);
    }
    let offsets = if locator.find_tag(Tag::TileOffsets)?.is_some() {
        Tag::TileOffsets
    } else {
        Tag::StripOffsets
    };
    let Some(start) = locator.get_tag_u64_vec(offsets)?.first().copied() else {
        return Ok(false);
    };
    let mut first = [0u8; 2];
    let mut source = open()?;
    Ok(source.seek(SeekFrom::Start(start)).is_ok()
        && source.read_exact(&mut first).is_ok()
        && first[0] == 0
        && first[1] & 1 == 1)
}

pub(crate) fn lsb_first<R: Read + Seek>(decoder: &mut Decoder<R>) -> tiff::TiffResult<bool> {
    Ok(decoder.find_tag_unsigned::<u16>(Tag::FillOrder)? == Some(2)
        && decoder.find_tag_unsigned::<u16>(Tag::Compression)? != Some(7))
}

const MAX_PREALLOCATED_RANGES: usize = 64 * 1024;

fn lsb_first_ranges<R: Read + Seek>(decoder: &mut Decoder<R>) -> tiff::TiffResult<Vec<(u64, u64)>> {
    if !lsb_first(decoder)? {
        return Ok(Vec::new());
    }
    let (offsets, counts) = if decoder.find_tag(Tag::TileOffsets)?.is_some() {
        (Tag::TileOffsets, Tag::TileByteCounts)
    } else {
        (Tag::StripOffsets, Tag::StripByteCounts)
    };
    let mut ranges: Vec<(u64, u64)> = decoder
        .get_tag_u64_vec(offsets)?
        .into_iter()
        .zip(decoder.get_tag_u64_vec(counts)?)
        .map(|(start, count)| (start, start.saturating_add(count)))
        .collect();
    ranges.sort_unstable();
    let mut merged: Vec<(u64, u64)> = Vec::with_capacity(ranges.len().min(MAX_PREALLOCATED_RANGES));
    for (start, end) in ranges {
        match merged.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    Ok(merged)
}

pub(crate) fn icc_profile<R: Read + Seek>(decoder: &mut Decoder<R>) -> Option<Vec<u8>> {
    guard::usable_icc_profile(decoder.get_tag_u8_vec(Tag::IccProfile).ok())
}

fn decode_at(
    path: &Path,
    ifd_offset: u64,
    reversed: Vec<(u64, u64)>,
    refuse: &impl Fn(image::ImageError) -> ImageError,
) -> Result<DecodedImage, ImageError> {
    let (reader, display) = image_page_reader(path, ifd_offset, reversed)?;
    let (image, _, _, _) = guard::decode_with(reader, &display, refuse, None, true)?;
    Ok(DecodedImage::from_dynamic(image))
}

type PageImageReader = ImageReader<BufReader<TiffPageReader<Metered<File>>>>;

fn page_reader(path: &Path, ifd_offset: u64) -> Result<TiffPageReader<Metered<File>>, ImageError> {
    let file = open_file(path).map_err(|source| ImageError::Read {
        path: path.display().to_string(),
        source,
    })?;
    open_page(path, file, ifd_offset)
}

fn open_page<R: Read + Seek>(
    path: &Path,
    file: R,
    ifd_offset: u64,
) -> Result<TiffPageReader<R>, ImageError> {
    TiffPageReader::new(file, ifd_offset, false)
        .map_err(|source| map_image_error(&path.display().to_string(), source))
}

fn image_page_reader(
    path: &Path,
    ifd_offset: u64,
    reversed: Vec<(u64, u64)>,
) -> Result<(PageImageReader, String), ImageError> {
    let reader = page_reader(path, ifd_offset)?
        .with_reversed(reversed)
        .with_lossless()
        .map_err(|source| map_image_error(&path.display().to_string(), source))?
        .with_lzw_tail();
    Ok((
        ImageReader::with_format(BufReader::new(reader), ImageFormat::Tiff),
        path.display().to_string(),
    ))
}

#[cfg(test)]
#[path = "../tests/support/tiff_fixtures.rs"]
mod fixture;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod fill_order_tests;

#[cfg(test)]
mod tiled_planar_tests;

#[cfg(test)]
mod tiled_lzw_tests;

#[cfg(test)]
mod unspecified_extra_sample;

#[cfg(test)]
mod cmyk_spare_samples;
