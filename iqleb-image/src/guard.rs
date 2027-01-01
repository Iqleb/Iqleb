use std::io::{BufRead, Cursor, Read, Seek, SeekFrom};
use std::sync::OnceLock;

use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};

use crate::charge::{charged_read_to_end, ChargeRefusal};
use crate::frames::gif_decoder::GifDecoder;
use crate::jpeg_colour::{ycbcr_to_rgb, ColourMarkers};
use crate::{iccp, EncodeFormat, ImageAxis, ImageError, ImageMemoryDetail};

pub const MAX_IMAGE_DECODE_BYTES: u64 = 1024 * 1024 * 1024;

pub const WORST_CASE_BYTES_PER_PIXEL: u64 = 4;

pub const MAX_IMAGE_DIMENSION: u32 = 32_768;

pub const MAX_ICC_PROFILE_BYTES: usize = 1024 * 1024;
const ICC_HEADER_BYTES: usize = 128;

pub const MAX_ANIMATION_PIXEL_COPIES: u64 = 1_000_000_000;

pub const MAX_DECODE_ALLOC_BYTES: u64 = 512 * 1024 * 1024;

pub const MAX_BUDGET_DECODE_ALLOC_BYTES: u64 = MAX_IMAGE_DECODE_BYTES;

pub const DECODE_PEAK_MULTIPLE: u64 = 3;

const PEAK_MILLIS_PNG_8_BIT: u64 = 4000;

const PEAK_MILLIS_PNG_16_BIT: u64 = 4600;

const PEAK_MILLIS_JPEG: u64 = 3900;

const PEAK_MILLIS_WEBP: u64 = 3900;

const PEAK_MILLIS_BMP: u64 = 3600;

const MIB: u64 = 1024 * 1024;

pub const ADDRESS_SPACE_OVERHEAD_BYTES: u64 = 256 * MIB;

pub fn usable_address_space(address_space: u64) -> u64 {
    address_space.saturating_sub(ADDRESS_SPACE_OVERHEAD_BYTES)
}

static MEMORY_BUDGET_SOURCE: OnceLock<fn() -> u64> = OnceLock::new();

static ADDRESS_SPACE_SOURCE: OnceLock<fn() -> Option<u64>> = OnceLock::new();

static TOTAL_BUDGET_SOURCE: OnceLock<fn() -> u64> = OnceLock::new();

static CONCURRENT_FILES_SOURCE: OnceLock<fn() -> u64> = OnceLock::new();

static ADVISED_FILES_SOURCE: OnceLock<fn(u64) -> u64> = OnceLock::new();

static ENCODE_TARGET_SOURCE: OnceLock<fn() -> Option<EncodeFormat>> = OnceLock::new();

thread_local! {
    static DECODE_SHARE: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

pub fn set_memory_budget_source(source: fn() -> u64) {
    let _ = MEMORY_BUDGET_SOURCE.set(source);
}

pub fn set_address_space_source(source: fn() -> Option<u64>) {
    let _ = ADDRESS_SPACE_SOURCE.set(source);
}

pub fn set_total_budget_source(source: fn() -> u64) {
    let _ = TOTAL_BUDGET_SOURCE.set(source);
}

pub fn set_concurrent_files_source(source: fn() -> u64) {
    let _ = CONCURRENT_FILES_SOURCE.set(source);
}

pub fn set_advised_files_source(source: fn(u64) -> u64) {
    let _ = ADVISED_FILES_SOURCE.set(source);
}

pub fn set_encode_target_source(source: fn() -> Option<EncodeFormat>) {
    let _ = ENCODE_TARGET_SOURCE.set(source);
}

fn concurrent_files() -> u64 {
    CONCURRENT_FILES_SOURCE
        .get()
        .map_or(1, |source| source().max(1))
}

fn advised_files(share: u64) -> u64 {
    let megabytes = share.div_ceil(MIB);
    ADVISED_FILES_SOURCE
        .get()
        .map_or(1, |source| source(megabytes.saturating_mul(MIB)).max(1))
}

pub(crate) fn forget_decode_charge() {
    DECODE_SHARE.set(0);
}

pub(crate) fn note_decode_charge(decoding: Decoding, needed: u64) {
    DECODE_SHARE.set(if decoding.follows_budget() {
        needed.saturating_mul(DECODE_PEAK_MULTIPLE)
    } else {
        0
    });
}

fn encode_floor(layout: Option<(image::ColorType, u32, u32)>) -> u64 {
    let target = ENCODE_TARGET_SOURCE.get().and_then(|source| source());
    layout
        .zip(target)
        .map_or(0, |((color, width, height), format)| {
            encode_bytes(format, color, width, height, 1)
        })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Decoding {
    Still(Option<ImageFormat>),
    Frames(ImageFormat),
    Psd,
}

impl Decoding {
    fn follows_budget(self) -> bool {
        match self {
            Decoding::Still(format) => format.is_some(),
            Decoding::Psd => true,
            Decoding::Frames(format) => matches!(
                format,
                ImageFormat::Gif | ImageFormat::Png | ImageFormat::WebP
            ),
        }
    }
}

fn memory_limit() -> u64 {
    MEMORY_BUDGET_SOURCE
        .get()
        .map_or(MAX_DECODE_ALLOC_BYTES, |source| {
            budgeted_alloc_bytes(source())
        })
}

fn address_space_limit() -> Option<u64> {
    ADDRESS_SPACE_SOURCE
        .get()
        .and_then(|source| source())
        .map(address_space_alloc_bytes)
}

pub(crate) fn decode_alloc_bytes(decoding: Decoding) -> u64 {
    if !decoding.follows_budget() {
        return MAX_DECODE_ALLOC_BYTES;
    }
    memory_limit().min(address_space_limit().unwrap_or(u64::MAX))
}

pub(crate) fn charged_bytes(decoding: Decoding, color: image::ColorType, decoded: u64) -> u64 {
    let millis = match decoding {
        Decoding::Still(Some(ImageFormat::Png)) => {
            if matches!(
                color,
                image::ColorType::L16
                    | image::ColorType::La16
                    | image::ColorType::Rgb16
                    | image::ColorType::Rgba16
            ) {
                PEAK_MILLIS_PNG_16_BIT
            } else {
                PEAK_MILLIS_PNG_8_BIT
            }
        }
        Decoding::Still(Some(ImageFormat::Jpeg)) => PEAK_MILLIS_JPEG,
        Decoding::Still(Some(ImageFormat::WebP)) => PEAK_MILLIS_WEBP,
        Decoding::Still(Some(ImageFormat::Bmp)) => PEAK_MILLIS_BMP,
        _ => return decoded,
    };
    decoded
        .saturating_mul(millis)
        .div_ceil(DECODE_PEAK_MULTIPLE * 1000)
}

pub(crate) fn budgeted_alloc_bytes(budget: u64) -> u64 {
    (budget / DECODE_PEAK_MULTIPLE).min(MAX_BUDGET_DECODE_ALLOC_BYTES)
}

pub(crate) fn address_space_alloc_bytes(address_space: u64) -> u64 {
    budgeted_alloc_bytes(usable_address_space(address_space))
}

const GIF_WORKING_BYTES_PER_PIXEL: u64 = 5;

const APNG_WORKING_BYTES_PER_PIXEL: u64 = 16;

const WIDE_BYTES_PER_PIXEL: u64 = 16;

const WIDE_RGB_BYTES_PER_PIXEL: u64 = 18;

const WEBP_PIXEL_COPY_BYTES_PER_PIXEL: u64 = 4;

const WEBP_OUTPUT_ALLOWANCE_BYTES_PER_PIXEL: u64 = 1;

const JPEG_CAPPED_WORKING_BYTES_PER_PIXEL: u64 = 13;

const JPEG_CAPPED_BUFFER_MULTIPLE: u64 = 5;

const WEBP_ANIMATION_BYTES_PER_PIXEL: u64 = 12;

const WEBP_LOSSY_ALPHA_ANIMATION_BYTES_PER_PIXEL: u64 = 15;

#[cfg(test)]
thread_local! {
    pub(crate) static LOWERED_ANIMATION_CEILING: std::cell::Cell<Option<u64>> =
        const { std::cell::Cell::new(None) };
}

pub fn decode_limits() -> Limits {
    decode_limits_for(Decoding::Still(None))
}

pub(crate) fn decode_limits_for(decoding: Decoding) -> Limits {
    let mut limits = Limits::no_limits();
    limits.max_image_width = Some(MAX_IMAGE_DIMENSION);
    limits.max_image_height = Some(MAX_IMAGE_DIMENSION);
    limits.max_alloc = Some(decode_alloc_bytes(decoding));
    limits
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageHeader {
    pub width: u32,
    pub height: u32,
    pub reoriented: bool,
}

impl ImageHeader {
    pub fn estimated_decode_bytes(self) -> u64 {
        estimated_decode_bytes(self.width, self.height)
    }

    pub fn estimated_webp_encode_bytes(self) -> u64 {
        webp_encode_bytes(image::ColorType::Rgba32F, self.width, self.height, 1)
    }

    pub fn estimated_png_encode_bytes(self) -> u64 {
        png_encode_bytes(image::ColorType::Rgba32F, self.width, self.height, 1)
    }

    pub fn estimated_bmp_encode_bytes(self) -> u64 {
        bmp_encode_bytes(image::ColorType::Rgba32F, self.width, self.height, 1)
    }

    pub fn estimated_tiff_encode_bytes(self) -> u64 {
        tiff_encode_bytes(image::ColorType::Rgba32F, self.width, self.height, 1)
    }
}

pub fn estimated_decode_bytes(width: u32, height: u32) -> u64 {
    u64::from(width)
        .saturating_mul(u64::from(height))
        .saturating_mul(WORST_CASE_BYTES_PER_PIXEL)
}

pub fn check_axes(source: &str, width: u32, height: u32) -> Result<(), ImageError> {
    let axes = [(ImageAxis::Wide, width), (ImageAxis::Tall, height)];
    if let Some((axis, size)) = axes
        .into_iter()
        .find(|&(_, size)| size > MAX_IMAGE_DIMENSION)
    {
        return Err(ImageError::AxisTooLarge {
            path: source.to_string(),
            axis,
            size,
        });
    }
    Ok(())
}

pub(crate) fn check_declared_axes<R: Read + Seek>(
    reader: &mut R,
    source: &str,
    format: Option<ImageFormat>,
) -> Result<(), ImageError> {
    if !matches!(format, Some(ImageFormat::Png | ImageFormat::Bmp)) {
        return Ok(());
    }
    let head = peek_head::<26, _>(reader, source)?;
    match declared_axes(&head) {
        Some((width, height)) => {
            check_axes(source, width, height)?;
            check_declared_size(source, format, width, height)
        }
        None => Ok(()),
    }
}

fn peek_head<const LENGTH: usize, R: Read + Seek>(
    reader: &mut R,
    source: &str,
) -> Result<Vec<u8>, ImageError> {
    let mut peek = || {
        let start = reader.stream_position()?;
        let mut head = Vec::with_capacity(LENGTH);
        reader.by_ref().take(LENGTH as u64).read_to_end(&mut head)?;
        reader.seek(std::io::SeekFrom::Start(start))?;
        Ok(head)
    };
    peek().map_err(|e| read_error(source, e))
}

mod bmp_offset;

pub const MAX_PNM_TEXT_BYTES: u64 = 256 * MIB;

const BMP_FILE_HEADER: usize = 14;

const BMP_LONGEST_HEADER: usize = 124;

pub(crate) fn check_bmp_variant<R: Read + Seek>(
    reader: &mut R,
    source: &str,
    format: Option<ImageFormat>,
) -> Result<(), ImageError> {
    if format != Some(ImageFormat::Bmp) {
        return Ok(());
    }
    let head = peek_head::<{ BMP_FILE_HEADER + BMP_LONGEST_HEADER }, _>(reader, source)?;
    match unsupported_bmp_variant(&head) {
        Some(variant) => Err(ImageError::UnsupportedBmpVariant {
            path: source.to_string(),
            variant: variant.to_string(),
        }),
        None => Ok(()),
    }
}

fn unsupported_bmp_variant(head: &[u8]) -> Option<&'static str> {
    if !head.starts_with(b"BM") {
        return None;
    }
    let size = u32::from_le_bytes(head.get(14..18)?.try_into().ok()?);
    if head.len() < BMP_FILE_HEADER + size as usize {
        return None;
    }
    match size {
        16 | 64 => Some("OS/2 v2 header"),
        40 | 52 | 56 | 108 | 124 => {
            let bits = u16::from_le_bytes(head.get(28..30)?.try_into().ok()?);
            let compression = u32::from_le_bytes(head.get(30..34)?.try_into().ok()?);
            match (compression, bits) {
                (4, _) => Some("JPEG compression"),
                (5, _) => Some("PNG compression"),
                (_, 64) => Some("64 bits per pixel"),
                _ => None,
            }
        }
        _ => None,
    }
}

pub(crate) fn check_animation_control<R: Read + Seek>(
    reader: &mut R,
    source: &str,
    format: Option<ImageFormat>,
    invalid: impl Fn(image::ImageError) -> ImageError,
) -> Result<(), ImageError> {
    if format != Some(ImageFormat::Png) {
        return Ok(());
    }
    if crate::animation_control::is_damaged(reader).map_err(|e| read_error(source, e))? {
        return Err(invalid(image::ImageError::Decoding(
            image::error::DecodingError::new(
                ImageFormat::Png.into(),
                "damaged animation control chunk",
            ),
        )));
    }
    Ok(())
}

fn check_declared_size(
    source: &str,
    format: Option<ImageFormat>,
    width: u32,
    height: u32,
) -> Result<(), ImageError> {
    if format != Some(ImageFormat::Bmp) {
        return Ok(());
    }
    if width != 0 && height != 0 {
        return Ok(());
    }
    Err(ImageError::EmptyAxis {
        path: source.to_string(),
        format: "BMP",
        width,
        height,
    })
}

fn read_error(source: &str, error: std::io::Error) -> ImageError {
    ImageError::Read {
        path: source.to_string(),
        source: error,
    }
}

fn charged_read_error(source: &str, error: std::io::Error) -> ImageError {
    match crate::charge::refusal_in(&error) {
        Some(refusal) => charged_refusal(source, refusal),
        None => read_error(source, error),
    }
}

fn charged_refusal(source: &str, refusal: &ChargeRefusal) -> ImageError {
    ImageError::NeedsMemory {
        path: source.to_string(),
        detail: ImageMemoryDetail::Charged {
            stage: refusal.stage.to_string(),
            required: refusal.shortfall.required,
            limit: refusal.shortfall.limit,
        },
    }
}

fn declared_axes(head: &[u8]) -> Option<(u32, u32)> {
    let word = |at: usize| <[u8; 4]>::try_from(head.get(at..at + 4)?).ok();
    if head.starts_with(b"\x89PNG\r\n\x1a\n") && head.get(12..16) == Some(b"IHDR") {
        return Some((u32::from_be_bytes(word(16)?), u32::from_be_bytes(word(20)?)));
    }
    if head.starts_with(b"BM") && u32::from_le_bytes(word(14)?) >= 40 {
        return Some((
            i32::from_le_bytes(word(18)?).unsigned_abs(),
            i32::from_le_bytes(word(22)?).unsigned_abs(),
        ));
    }
    None
}

pub(crate) fn check_pnm_text<R: Read + Seek>(
    reader: &mut R,
    source: &str,
    format: Option<ImageFormat>,
) -> Result<(), ImageError> {
    if format != Some(ImageFormat::Pnm) {
        return Ok(());
    }
    let mut magic = [0u8; 2];
    let mut measure = || {
        let start = reader.stream_position()?;
        let read = reader.read(&mut magic)?;
        let end = reader.seek(SeekFrom::End(0))?;
        reader.seek(SeekFrom::Start(start))?;
        Ok((read, end.saturating_sub(start)))
    };
    let (read, text_bytes) = measure().map_err(|e| read_error(source, e))?;
    if read == 2
        && magic[0] == b'P'
        && matches!(magic[1], b'1'..=b'3')
        && text_bytes > MAX_PNM_TEXT_BYTES
    {
        return Err(ImageError::NeedsMemory {
            path: source.to_string(),
            detail: ImageMemoryDetail::DecoderLimits {
                max_dimension: MAX_IMAGE_DIMENSION.to_string(),
                max_alloc: human_bytes(MAX_DECODE_ALLOC_BYTES),
                message: format!(
                    "its ASCII samples are {} of text, above the {} text limit; \
                     re-save it as binary (P4, P5 or P6)",
                    mebibytes(text_bytes),
                    mebibytes(MAX_PNM_TEXT_BYTES),
                ),
            },
        });
    }
    Ok(())
}

pub fn check_dimensions(source: &str, width: u32, height: u32) -> Result<(), ImageError> {
    check_axes(source, width, height)?;
    let needed = estimated_decode_bytes(width, height);
    if needed > MAX_IMAGE_DECODE_BYTES {
        return Err(ImageError::NeedsMemory {
            path: source.to_string(),
            detail: ImageMemoryDetail::HeaderTooBig {
                width,
                height,
                size: human_bytes(needed),
                limit: human_bytes(MAX_IMAGE_DECODE_BYTES),
            },
        });
    }
    Ok(())
}

pub(crate) fn check_in_house_decode(
    source: &str,
    label: &'static str,
    decoding: Decoding,
    width: u32,
    height: u32,
    bytes_per_pixel: u64,
) -> Result<(), ImageError> {
    check_axes(source, width, height)?;
    if width == 0 || height == 0 {
        return Err(ImageError::EmptyAxis {
            path: source.to_string(),
            format: label,
            width,
            height,
        });
    }
    check_dimensions(source, width, height)?;
    let needed = u64::from(width) * u64::from(height) * bytes_per_pixel;
    decode_limits_for(decoding)
        .reserve_usize(needed as usize)
        .map_err(|_| ImageError::NeedsMemory {
            path: source.to_string(),
            detail: sized_limits_detail(decoding, needed, "decoding it", None, None),
        })?;
    note_decode_charge(decoding, needed);
    Ok(())
}

pub(crate) fn apng_decode_bytes(width: u32, height: u32, color: image::ColorType) -> u64 {
    use image::ColorType;
    let per_pixel = match color {
        ColorType::Rgb16 => WIDE_RGB_BYTES_PER_PIXEL,
        ColorType::L16 | ColorType::La16 | ColorType::Rgba16 => WIDE_BYTES_PER_PIXEL,
        narrow => APNG_WORKING_BYTES_PER_PIXEL + u64::from(narrow.bytes_per_pixel()),
    };
    (u64::from(width) * u64::from(height)).saturating_mul(per_pixel)
}

pub(crate) fn check_wide_frame_decode<F>(
    decoder: &impl ImageDecoder,
    source: &str,
    invalid: &F,
) -> Result<(), ImageError>
where
    F: Fn(image::ImageError) -> ImageError,
{
    let (width, height) = decoder.dimensions();
    let needed = apng_decode_bytes(width, height, decoder.color_type());
    let decoding = Decoding::Frames(ImageFormat::Png);
    decode_limits_for(decoding)
        .reserve(needed)
        .map_err(|e| sized_limit_rejection(e, source, invalid, decoding, needed, None))?;
    note_decode_charge(decoding, needed);
    Ok(())
}

pub(crate) fn gif_encode_bytes(color: image::ColorType, width: u32, height: u32, held: u64) -> u64 {
    layout_encode_bytes(color, width, height, held, GIF_WORKING_BYTES_PER_PIXEL)
}

pub fn webp_encode_bytes(color: image::ColorType, width: u32, height: u32, held: u64) -> u64 {
    let expansion = if color == image::ColorType::Rgba8 {
        0
    } else {
        WEBP_PIXEL_COPY_BYTES_PER_PIXEL
    };
    layout_encode_bytes(
        color,
        width,
        height,
        held,
        expansion + WEBP_PIXEL_COPY_BYTES_PER_PIXEL,
    )
}

fn png_working_bytes_per_pixel(color: image::ColorType) -> u64 {
    use image::ColorType;
    match color {
        ColorType::L8 => 4,
        ColorType::La8 => 7,
        ColorType::Rgb8 => 12,
        ColorType::Rgba8 => 19,
        ColorType::L16 => 9,
        ColorType::La16 => 23,
        ColorType::Rgb16 => 32,
        ColorType::Rgba16 => 34,
        ColorType::Rgb32F => 38,
        _ => 42,
    }
}

fn bmp_working_bytes_per_pixel(color: image::ColorType) -> u64 {
    use image::ColorType;
    match color {
        ColorType::L16 => 1,
        ColorType::Rgb16 | ColorType::Rgb32F => 3,
        ColorType::La8 | ColorType::La16 | ColorType::Rgba16 | ColorType::Rgba32F => 4,
        _ => 0,
    }
}

fn tiff_working_bytes_per_pixel(color: image::ColorType) -> u64 {
    use image::ColorType;
    match color {
        ColorType::La8 => 4,
        ColorType::La16 => 8,
        _ => 0,
    }
}

fn layout_encode_bytes(
    color: image::ColorType,
    width: u32,
    height: u32,
    held: u64,
    working: u64,
) -> u64 {
    u64::from(width)
        .saturating_mul(u64::from(height))
        .saturating_mul(u64::from(color.bytes_per_pixel()) * held + working)
}

pub fn png_encode_bytes(color: image::ColorType, width: u32, height: u32, held: u64) -> u64 {
    layout_encode_bytes(
        color,
        width,
        height,
        held,
        png_working_bytes_per_pixel(color),
    )
}

pub fn bmp_encode_bytes(color: image::ColorType, width: u32, height: u32, held: u64) -> u64 {
    layout_encode_bytes(
        color,
        width,
        height,
        held,
        bmp_working_bytes_per_pixel(color),
    )
}

pub fn tiff_encode_bytes(color: image::ColorType, width: u32, height: u32, held: u64) -> u64 {
    layout_encode_bytes(
        color,
        width,
        height,
        held,
        tiff_working_bytes_per_pixel(color),
    )
}

fn encode_bytes(
    format: EncodeFormat,
    color: image::ColorType,
    width: u32,
    height: u32,
    held: u64,
) -> u64 {
    match format {
        EncodeFormat::Webp => webp_encode_bytes(color, width, height, held),
        EncodeFormat::Png => png_encode_bytes(color, width, height, held),
        EncodeFormat::Bmp => bmp_encode_bytes(color, width, height, held),
        EncodeFormat::Tiff => tiff_encode_bytes(color, width, height, held),
        _ => 0,
    }
}

pub fn capped_jpeg_encode_bytes(
    color: image::ColorType,
    width: u32,
    height: u32,
    held: u64,
    limit: u64,
) -> u64 {
    let pixels = u64::from(width).saturating_mul(u64::from(height));
    let buffers = pixels
        .saturating_mul(JPEG_CAPPED_WORKING_BYTES_PER_PIXEL)
        .min(limit.saturating_mul(JPEG_CAPPED_BUFFER_MULTIPLE));
    pixels
        .saturating_mul(u64::from(color.bytes_per_pixel()) * held)
        .saturating_add(buffers)
}

fn encode_limits() -> (u64, Option<u64>) {
    let budget = TOTAL_BUDGET_SOURCE
        .get()
        .or_else(|| MEMORY_BUDGET_SOURCE.get())
        .map_or(MAX_DECODE_ALLOC_BYTES, |source| source());
    let address_space = ADDRESS_SPACE_SOURCE
        .get()
        .and_then(|source| source())
        .map(usable_address_space);
    (budget, address_space)
}

pub fn webp_output_allowance_bytes(color: image::ColorType, width: u32, height: u32) -> u64 {
    u64::from(width)
        .saturating_mul(u64::from(height))
        .saturating_mul(u64::from(color.channel_count()) + WEBP_OUTPUT_ALLOWANCE_BYTES_PER_PIXEL)
}

pub(crate) fn check_encode_memory(
    format: EncodeFormat,
    color: image::ColorType,
    width: u32,
    height: u32,
    held: u64,
) -> Result<(), ImageError> {
    match format {
        EncodeFormat::Gif => check_gif_encode_memory(color, width, height, held),
        EncodeFormat::Webp => {
            let (budget, address_space) = encode_limits();
            webp_encode_verdict(color, width, height, held, budget, address_space)
        }
        EncodeFormat::Png | EncodeFormat::Bmp | EncodeFormat::Tiff => check_charged_encode_memory(
            format,
            color,
            (width, height),
            encode_bytes(format, color, width, height, held),
        ),
        _ => Ok(()),
    }
}

fn webp_encode_verdict(
    color: image::ColorType,
    width: u32,
    height: u32,
    held: u64,
    budget: u64,
    address_space: Option<u64>,
) -> Result<(), ImageError> {
    encode_verdict(
        EncodeFormat::Webp,
        color,
        (width, height),
        webp_encode_bytes(color, width, height, held),
        webp_output_allowance_bytes(color, width, height),
        budget,
        address_space,
    )
}

fn check_charged_encode_memory(
    format: EncodeFormat,
    color: image::ColorType,
    (width, height): (u32, u32),
    needed: u64,
) -> Result<(), ImageError> {
    let (budget, address_space) = encode_limits();
    encode_verdict(
        format,
        color,
        (width, height),
        needed,
        0,
        budget,
        address_space,
    )
}

pub(crate) fn check_capped_jpeg_encode_memory(
    color: image::ColorType,
    width: u32,
    height: u32,
    held: u64,
    limit: u64,
) -> Result<(), ImageError> {
    check_charged_encode_memory(
        EncodeFormat::Jpeg,
        color,
        (width, height),
        capped_jpeg_encode_bytes(color, width, height, held, limit),
    )
}

fn encode_verdict(
    format: EncodeFormat,
    color: image::ColorType,
    (width, height): (u32, u32),
    needed: u64,
    allowance: u64,
    budget: u64,
    address_space: Option<u64>,
) -> Result<(), ImageError> {
    let with_output = needed.saturating_add(allowance);
    let budget_short = needed > budget;
    let space_short = address_space.is_some_and(|limit| with_output > limit);
    if !budget_short && !space_short {
        return Ok(());
    }
    let (shown, limit) = match (budget_short, address_space) {
        (false, Some(space)) => (with_output, space),
        _ => (needed, budget),
    };
    let advised = if space_short { with_output } else { needed };
    let advice = raise_advice(
        advised,
        1,
        if budget_short { budget } else { u64::MAX },
        address_space,
        (1, 1),
        decode_megabytes(DECODE_SHARE.get()),
    );
    let label = format.label();
    Err(ImageError::EncodeNeedsMemory {
        detail: ImageMemoryDetail::DecoderLimits {
            max_dimension: MAX_IMAGE_DIMENSION.to_string(),
            max_alloc: human_bytes(limit),
            message: format!(
                "writing a {width}×{height} {color:?} image as {label} needs {} of working memory, above the {} limit{advice}",
                mebibytes(shown),
                mebibytes(limit),
            ),
        },
    })
}

fn check_gif_encode_memory(
    color: image::ColorType,
    width: u32,
    height: u32,
    held: u64,
) -> Result<(), ImageError> {
    let needed = gif_encode_bytes(color, width, height, held);
    decode_limits()
        .reserve(needed)
        .map_err(|_| ImageError::EncodeNeedsMemory {
            detail: ImageMemoryDetail::DecoderLimits {
                max_dimension: MAX_IMAGE_DIMENSION.to_string(),
                max_alloc: human_bytes(MAX_DECODE_ALLOC_BYTES),
                message: format!(
                    "writing a {width}×{height} {color:?} image as GIF needs {} of working memory",
                    human_bytes(needed)
                ),
            },
        })
}

fn animated_webp_decode_bytes((width, height, lossy_alpha): (u32, u32, bool)) -> u64 {
    let per_pixel = if lossy_alpha {
        WEBP_LOSSY_ALPHA_ANIMATION_BYTES_PER_PIXEL
    } else {
        WEBP_ANIMATION_BYTES_PER_PIXEL
    };
    u64::from(width)
        .saturating_mul(u64::from(height))
        .saturating_mul(per_pixel)
}

pub(crate) fn animated_webp_extra_bytes<R: Read + Seek>(
    reader: &mut R,
    source: &str,
) -> Result<u64, ImageError> {
    let canvas = crate::frames::webp::animated_canvas(&mut *reader);
    reader.rewind().map_err(|e| read_error(source, e))?;
    Ok(canvas.map_or(0, |canvas| {
        animated_webp_decode_bytes(canvas) - estimated_decode_bytes(canvas.0, canvas.1)
    }))
}

pub(crate) fn check_animated_webp_decode<R, F>(
    reader: &mut R,
    source: &str,
    invalid: &F,
) -> Result<(), ImageError>
where
    R: Read + Seek,
    F: Fn(image::ImageError) -> ImageError,
{
    let canvas = crate::frames::webp::animated_canvas(&mut *reader);
    reader.rewind().map_err(|e| read_error(source, e))?;
    let decoding = Decoding::Frames(ImageFormat::WebP);
    match canvas {
        Some(canvas) => {
            let needed = animated_webp_decode_bytes(canvas);
            decode_limits_for(decoding)
                .reserve(needed)
                .map_err(|e| sized_limit_rejection(e, source, invalid, decoding, needed, None))?;
            note_decode_charge(decoding, needed);
            Ok(())
        }
        None => Ok(()),
    }
}

const WIDEST_DECODED_BYTES_PER_PIXEL: u64 = 8;

pub(crate) fn budgeted_frame_concurrency(width: u32, height: u32) -> usize {
    MEMORY_BUDGET_SOURCE
        .get()
        .map_or(usize::MAX, |source| frames_within(source(), width, height))
}

pub(crate) fn frames_within(budget: u64, width: u32, height: u32) -> usize {
    let per_frame = u64::from(width)
        .saturating_mul(u64::from(height))
        .saturating_mul(WIDEST_DECODED_BYTES_PER_PIXEL * DECODE_PEAK_MULTIPLE)
        .max(1);
    usize::try_from(budget / per_frame)
        .unwrap_or(usize::MAX)
        .max(1)
}

pub(crate) fn animated_webp_concurrency(canvas: (u32, u32, bool)) -> usize {
    let fits = decode_alloc_bytes(Decoding::Frames(ImageFormat::WebP))
        / animated_webp_decode_bytes(canvas).max(1);
    usize::try_from(fits).unwrap_or(usize::MAX).max(1)
}

pub(crate) fn apng_concurrency(width: u32, height: u32, color: image::ColorType) -> usize {
    let fits = decode_alloc_bytes(Decoding::Frames(ImageFormat::Png))
        / apng_decode_bytes(width, height, color).max(1);
    usize::try_from(fits).unwrap_or(usize::MAX).max(1)
}

pub(crate) fn check_animation_reach(
    source: &str,
    index: usize,
    width: u32,
    height: u32,
) -> Result<(), ImageError> {
    #[cfg(test)]
    let ceiling = LOWERED_ANIMATION_CEILING
        .get()
        .unwrap_or(MAX_ANIMATION_PIXEL_COPIES);
    #[cfg(not(test))]
    let ceiling = MAX_ANIMATION_PIXEL_COPIES;
    let copies = (index as u64 + 1)
        .saturating_mul(u64::from(width))
        .saturating_mul(u64::from(height));
    if copies <= ceiling {
        return Ok(());
    }
    Err(ImageError::NeedsMemory {
        path: source.to_string(),
        detail: ImageMemoryDetail::DecoderLimits {
            max_dimension: MAX_IMAGE_DIMENSION.to_string(),
            max_alloc: human_bytes(MAX_DECODE_ALLOC_BYTES),
            message: format!(
                "animation frame {index} on a {width}×{height} canvas needs {copies} pixel \
                 copies — above the {ceiling} ceiling on frames × canvas area"
            ),
        },
    })
}

pub(crate) fn read_header_with<'a, R, F>(
    reader: ImageReader<R>,
    source: &str,
    invalid: F,
    trailing: Option<image::metadata::Orientation>,
    charged: bool,
) -> Result<(ImageHeader, image::ColorType, image::metadata::Orientation), ImageError>
where
    R: BufRead + Seek + 'a,
    F: Fn(image::ImageError) -> ImageError,
{
    let reader = variant_checked(reader, source, false)?;
    let (reader, _) = colour_corrected(reader, source, false)?;
    let (decoder, header, orientation) = prepare(reader, source, &invalid, trailing, charged)?;
    Ok((header, decoder.color_type(), orientation))
}

type Decoded = (
    DynamicImage,
    Option<Vec<u8>>,
    image::metadata::Orientation,
    bool,
);

pub(crate) fn decode_with<'a, R, F>(
    reader: ImageReader<R>,
    source: &str,
    invalid: F,
    trailing: Option<image::metadata::Orientation>,
    pixels: bool,
) -> Result<Decoded, ImageError>
where
    R: BufRead + Seek + 'a,
    F: Fn(image::ImageError) -> ImageError,
{
    let reader = variant_checked(reader, source, pixels)?;
    let (reader, ycbcr_decoded_as_rgb) = colour_corrected(reader, source, true)?;
    let reader = container_checked(reader).map_err(&invalid)?;
    let reader = animated_webp_checked(reader, source, &invalid)?;
    let (mut decoder, _, orientation) = prepare(reader, source, &invalid, trailing, true)?;
    let icc = read_icc_profile(&mut decoder);
    let camera_data = holds_camera_data(&mut decoder);
    let mut image = DynamicImage::from_decoder(decoder).map_err(&invalid)?;
    if ycbcr_decoded_as_rgb {
        ycbcr_to_rgb(&mut image);
    }
    image.apply_orientation(orientation);
    Ok((image, icc, orientation, camera_data))
}

pub(crate) trait SeekableInput: BufRead + Seek {}

impl<T: BufRead + Seek> SeekableInput for T {}

pub(crate) fn colour_corrected<'a, R: BufRead + Seek + 'a>(
    reader: ImageReader<R>,
    source: &str,
    through_scans: bool,
) -> Result<(ImageReader<Box<dyn SeekableInput + 'a>>, bool), ImageError> {
    let format = reader.format();
    let mut inner = reader.into_inner();
    let mut convert = false;
    let mut patches = Vec::new();
    if format == Some(ImageFormat::Jpeg) {
        let markers = ColourMarkers::read(&mut inner, through_scans);
        convert = markers.ycbcr_decoded_as_rgb();
        patches = markers.adobe_patches();
        inner.rewind().map_err(|error| read_error(source, error))?;
    }
    let inner: Box<dyn SeekableInput + 'a> = if patches.is_empty() {
        Box::new(inner)
    } else {
        let length = inner
            .seek(SeekFrom::End(0))
            .and_then(|length| inner.rewind().map(|()| length))
            .map_err(|error| read_error(source, error))?;
        let mut bytes = charged_read_to_end(&mut inner, "JPEG colour repair", length)
            .map_err(|error| charged_read_error(source, error))?;
        for (at, byte) in patches {
            if let Some(slot) = bytes.get_mut(at as usize) {
                *slot = byte;
            }
        }
        Box::new(Cursor::new(bytes))
    };
    let mut reader = ImageReader::new(inner);
    if let Some(format) = format {
        reader.set_format(format);
    }
    Ok((reader, convert))
}

pub(crate) fn exif_orientation(
    decoder: &mut impl ImageDecoder,
) -> image::ImageResult<image::metadata::Orientation> {
    use image::metadata::Orientation;
    let orientation = decoder.orientation()?;
    if orientation != Orientation::NoTransforms {
        return Ok(orientation);
    }
    Ok(decoder
        .exif_metadata()?
        .as_deref()
        .and_then(orientation_of)
        .unwrap_or(Orientation::NoTransforms))
}

pub(crate) fn holds_camera_data(decoder: &mut impl ImageDecoder) -> bool {
    decoder
        .exif_metadata()
        .ok()
        .flatten()
        .is_some_and(|exif| crate::raw_preview::holds_camera_data(&exif))
}

pub(crate) fn orientation_of(payload: &[u8]) -> Option<image::metadata::Orientation> {
    use image::metadata::Orientation;
    let tiff = payload.strip_prefix(b"Exif\0\0").unwrap_or(payload);
    Orientation::from_exif_chunk(tiff)
        .or_else(|| Orientation::from_exif_chunk(&long_orientation_as_short(tiff)?))
}

fn long_orientation_as_short(tiff: &[u8]) -> Option<Vec<u8>> {
    let big = match tiff.get(..4)? {
        b"II*\0" => false,
        b"MM\0*" => true,
        _ => return None,
    };
    let short = |at: usize| {
        let bytes = [*tiff.get(at)?, *tiff.get(at + 1)?];
        Some(if big {
            u16::from_be_bytes(bytes)
        } else {
            u16::from_le_bytes(bytes)
        })
    };
    let word = |at: usize| {
        let bytes = [
            *tiff.get(at)?,
            *tiff.get(at + 1)?,
            *tiff.get(at + 2)?,
            *tiff.get(at + 3)?,
        ];
        Some(if big {
            u32::from_be_bytes(bytes)
        } else {
            u32::from_le_bytes(bytes)
        })
    };
    let ifd = word(4)? as usize;
    (0..usize::from(short(ifd)?)).find_map(|entry| {
        let at = ifd + 2 + entry * 12;
        let long_one = short(at)? == 0x112 && short(at + 2)? == 4 && word(at + 4)? == 1;
        let value = u16::try_from(word(at + 8)?)
            .ok()
            .filter(|v| (1..=8).contains(v))?;
        long_one.then(|| {
            let mut fixed = tiff.to_vec();
            let value = if big {
                value.to_be_bytes()
            } else {
                value.to_le_bytes()
            };
            let kind = if big {
                3u16.to_be_bytes()
            } else {
                3u16.to_le_bytes()
            };
            fixed[at + 2..at + 4].copy_from_slice(&kind);
            fixed[at + 8..at + 10].copy_from_slice(&value);
            fixed[at + 10..at + 12].fill(0);
            fixed
        })
    })
}

pub(crate) fn read_icc_profile(decoder: &mut impl ImageDecoder) -> Option<Vec<u8>> {
    usable_icc_profile(decoder.icc_profile().ok().flatten())
}

pub(crate) fn usable_icc_profile(profile: Option<Vec<u8>>) -> Option<Vec<u8>> {
    let mut profile = profile?;
    if !(ICC_HEADER_BYTES..=MAX_ICC_PROFILE_BYTES).contains(&profile.len())
        || profile[36..40] != *b"acsp"
    {
        return None;
    }
    let declared = u32::from_be_bytes(profile[..4].try_into().ok()?) as usize;
    if declared != profile.len() {
        if !(ICC_HEADER_BYTES..profile.len()).contains(&declared) || !tags_fit(&profile[..declared])
        {
            return None;
        }
        profile.truncate(declared);
    }
    Some(profile)
}

fn tags_fit(profile: &[u8]) -> bool {
    let word = |at: usize| {
        profile
            .get(at..at + 4)
            .map(|bytes| u32::from_be_bytes(bytes.try_into().unwrap()) as usize)
    };
    let Some(count) = word(ICC_HEADER_BYTES) else {
        return false;
    };
    (0..count).all(|tag| {
        let entry = ICC_HEADER_BYTES + 4 + tag * 12;
        matches!((word(entry + 4), word(entry + 8)), (Some(offset), Some(size))
            if offset.checked_add(size).is_some_and(|end| end <= profile.len()))
    })
}

fn container_checked<R: BufRead + Seek>(
    reader: ImageReader<R>,
) -> image::ImageResult<ImageReader<R>> {
    let Some(format @ (ImageFormat::WebP | ImageFormat::Jpeg)) = reader.format() else {
        return Ok(reader);
    };
    let mut inner = reader.into_inner();
    if format == ImageFormat::WebP {
        crate::frames::webp::check_vp8_size(&mut inner)?;
        inner.rewind()?;
        crate::integrity::check_webp(&mut inner)?;
    } else {
        crate::integrity::check_jpeg(&mut inner)?;
        inner.rewind()?;
        if crate::jpeg_segments::first_scan_omits_components(&mut inner) {
            return Err(crate::authored(
                ImageFormat::Jpeg,
                "a multi-scan sequential JPEG is not supported",
            ));
        }
    }
    inner.rewind()?;
    Ok(ImageReader::with_format(inner, format))
}

fn variant_checked<R: BufRead + Seek>(
    reader: ImageReader<R>,
    source: &str,
    pixels: bool,
) -> Result<ImageReader<R>, ImageError> {
    if reader.format() != Some(ImageFormat::Jpeg) {
        return Ok(reader);
    }
    let mut inner = reader.into_inner();
    let variant = crate::jpeg_segments::unsupported_variant(&mut inner, pixels);
    if let Some(variant) = variant {
        return Err(ImageError::UnsupportedJpegVariant {
            path: source.to_string(),
            variant,
        });
    }
    inner.rewind().map_err(|error| read_error(source, error))?;
    Ok(ImageReader::with_format(inner, ImageFormat::Jpeg))
}

fn animated_webp_checked<R, F>(
    reader: ImageReader<R>,
    source: &str,
    invalid: &F,
) -> Result<ImageReader<R>, ImageError>
where
    R: BufRead + Seek,
    F: Fn(image::ImageError) -> ImageError,
{
    if reader.format() != Some(ImageFormat::WebP) {
        return Ok(reader);
    }
    let mut inner = reader.into_inner();
    check_animated_webp_decode(&mut inner, source, invalid)?;
    Ok(ImageReader::with_format(inner, ImageFormat::WebP))
}

fn prepare<'a, R, F>(
    reader: ImageReader<R>,
    source: &str,
    invalid: &F,
    trailing: Option<image::metadata::Orientation>,
    charged: bool,
) -> Result<
    (
        impl ImageDecoder + 'a,
        ImageHeader,
        image::metadata::Orientation,
    ),
    ImageError,
>
where
    R: BufRead + Seek + 'a,
    F: Fn(image::ImageError) -> ImageError,
{
    let format = reader.format();
    let decoding = Decoding::Still(format);
    let mut inner = reader.into_inner();
    check_declared_axes(&mut inner, source, format)?;
    check_pnm_text(&mut inner, source, format)?;
    check_bmp_variant(&mut inner, source, format)?;
    bmp_offset::check(&mut inner, source, format, invalid)?;
    check_animation_control(&mut inner, source, format, invalid)?;
    let spliced =
        iccp::without_oversized_iccp(inner).map_err(|e| invalid(image::ImageError::IoError(e)))?;
    let mut composition = 0;
    let mut open_limits = decode_limits_for(decoding);
    open_limits.max_image_width = None;
    open_limits.max_image_height = None;
    let mut decoder: Box<dyn ImageDecoder + 'a> = if format == Some(ImageFormat::Gif) {
        let gif = GifDecoder::new(spliced).map_err(|e| limit_rejection(e, source, invalid))?;
        composition = gif.composition_bytes();
        Box::new(gif)
    } else if format == Some(ImageFormat::Png) {
        Box::new(
            crate::png_decoder::PngDecoder::with_limits(spliced, open_limits)
                .map_err(|e| limit_rejection(e, source, invalid))?,
        )
    } else {
        let mut reader = ImageReader::new(spliced);
        if let Some(format) = format {
            reader.set_format(format);
        }
        reader.limits(open_limits);
        Box::new(
            reader
                .into_decoder()
                .map_err(|e| limit_rejection(e, source, invalid))?,
        )
    };

    let (width, height) = decoder.dimensions();
    check_dimensions(source, width, height)?;

    if charged {
        let needed = decoder.total_bytes().saturating_add(composition);
        let needed = charged_bytes(decoding, decoder.color_type(), needed);
        let mut limits = decode_limits_for(decoding);
        let tiff_limits = (format == Some(ImageFormat::Tiff)).then(|| limits.clone());
        let layout = Some((decoder.color_type(), width, height));
        limits
            .reserve(needed)
            .map_err(|e| sized_limit_rejection(e, source, invalid, decoding, needed, layout))?;
        note_decode_charge(decoding, needed);
        decoder
            .set_limits(tiff_limits.unwrap_or(limits))
            .map_err(|e| limit_rejection(e, source, invalid))?;
    }

    let mut orientation =
        exif_orientation(&mut decoder).map_err(|e| limit_rejection(e, source, invalid))?;
    if orientation == image::metadata::Orientation::NoTransforms {
        orientation = trailing.unwrap_or(orientation);
    }

    Ok((
        decoder,
        ImageHeader {
            width,
            height,
            reoriented: orientation != image::metadata::Orientation::NoTransforms,
        },
        orientation,
    ))
}

pub(crate) fn charge_rejection<F>(error: image::ImageError, source: &str, invalid: &F) -> ImageError
where
    F: Fn(image::ImageError) -> ImageError,
{
    if let image::ImageError::IoError(io) = &error {
        if let Some(refusal) = crate::charge::refusal_in(io) {
            return charged_refusal(source, refusal);
        }
    }
    invalid(error)
}

pub(crate) fn limit_rejection<F>(error: image::ImageError, source: &str, invalid: &F) -> ImageError
where
    F: Fn(image::ImageError) -> ImageError,
{
    match &error {
        image::ImageError::Limits(limit) => ImageError::NeedsMemory {
            path: source.to_string(),
            detail: ImageMemoryDetail::DecoderLimits {
                max_dimension: MAX_IMAGE_DIMENSION.to_string(),
                max_alloc: human_bytes(MAX_DECODE_ALLOC_BYTES),
                message: limit.to_string(),
            },
        },
        _ => charge_rejection(error, source, invalid),
    }
}

pub(crate) fn sized_limit_rejection<F>(
    error: image::ImageError,
    source: &str,
    invalid: &F,
    decoding: Decoding,
    needed: u64,
    layout: Option<(image::ColorType, u32, u32)>,
) -> ImageError
where
    F: Fn(image::ImageError) -> ImageError,
{
    match error {
        image::ImageError::Limits(_) => ImageError::NeedsMemory {
            path: source.to_string(),
            detail: sized_limits_detail(decoding, needed, "decoding it", None, layout),
        },
        error => limit_rejection(error, source, invalid),
    }
}

pub(crate) fn sized_limits_detail(
    decoding: Decoding,
    needed: u64,
    what: &str,
    without_strips: Option<u64>,
    layout: Option<(image::ColorType, u32, u32)>,
) -> ImageMemoryDetail {
    let limit = decode_alloc_bytes(decoding);
    let strips_help = without_strips.is_some_and(|decoded| decoded <= limit);
    let advice = budget_advice(
        decoding,
        needed,
        strips_help,
        memory_limit(),
        address_space_limit(),
        encode_floor(layout),
    );
    ImageMemoryDetail::DecoderLimits {
        max_dimension: MAX_IMAGE_DIMENSION.to_string(),
        max_alloc: human_bytes(limit),
        message: format!(
            "{what} needs {} of working memory, above the {} limit{}",
            mebibytes(needed),
            mebibytes(limit),
            advice,
        ),
    }
}

fn decode_megabytes(share: u64) -> u64 {
    share.div_ceil(MIB).saturating_mul(advised_files(share))
}

fn mebibytes(bytes: u64) -> String {
    format!("{:.1} MiB", bytes as f64 / MIB as f64)
}

pub(crate) fn budget_advice(
    decoding: Decoding,
    needed: u64,
    strips_help: bool,
    memory_limit: u64,
    address_space_limit: Option<u64>,
    encode_floor: u64,
) -> String {
    if !decoding.follows_budget() {
        return "; no setting raises this limit, so only a smaller image fits".to_string();
    }
    let restrip = " in strips of a few rows";
    if needed > MAX_BUDGET_DECODE_ALLOC_BYTES {
        let ceiling = human_bytes(MAX_BUDGET_DECODE_ALLOC_BYTES);
        return if strips_help {
            format!("; no setting raises it above {ceiling}, but re-saving it{restrip} would fit")
        } else {
            format!("; no setting raises it above {ceiling}, so only a smaller image fits")
        };
    }
    let raise = raise_advice(
        needed,
        DECODE_PEAK_MULTIPLE,
        memory_limit,
        address_space_limit,
        (
            concurrent_files(),
            advised_files(needed.saturating_mul(DECODE_PEAK_MULTIPLE)),
        ),
        encode_floor.div_ceil(MIB),
    );
    if strips_help {
        format!("{raise}, or re-saving it{restrip} would fit")
    } else {
        raise
    }
}

fn raise_advice(
    needed: u64,
    multiple: u64,
    memory_limit: u64,
    address_space_limit: Option<u64>,
    (files, advised_files): (u64, u64),
    floor_megabytes: u64,
) -> String {
    let memory_short = needed > memory_limit;
    let megabytes = needed
        .saturating_mul(multiple)
        .div_ceil(MIB)
        .saturating_mul(advised_files)
        .max(floor_megabytes);
    let kilobytes = needed
        .saturating_mul(multiple)
        .saturating_add(ADDRESS_SPACE_OVERHEAD_BYTES)
        .div_ceil(1024)
        .saturating_mul(if memory_short { advised_files } else { files });
    let space_short = address_space_limit.is_some_and(|limit| needed > limit);
    match (memory_short, space_short) {
        (false, true) => format!(
            "; raising the address-space limit (ulimit -v) to {kilobytes} KiB or more would allow it"
        ),
        (true, true) => format!(
            "; IQLEB_MEMORY_BUDGET_MB={megabytes} together with an address-space limit (ulimit -v) of {kilobytes} KiB or more would allow it"
        ),
        _ => format!("; IQLEB_MEMORY_BUDGET_MB={megabytes} or more would allow it"),
    }
}

pub(crate) fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod budget_tests;

#[cfg(test)]
mod gif_encode_tests;

#[cfg(test)]
mod tests;
