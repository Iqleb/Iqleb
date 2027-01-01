#![forbid(unsafe_code)]

const _: Option<&str> = option_env!("IQLEB_CHECKOUT");

mod animation_control;
#[cfg(test)]
mod authored_tests;
mod charge;
mod count_text;
mod decode;
mod encode;
mod end_supply;
mod error;
mod extensions;
mod failure_text;
#[cfg(test)]
mod fixtures;
mod format;
mod frames;
mod gif_extensions;
pub mod guard;
mod iccp;
mod icon;
mod integrity;
mod jpeg_colour;
mod jpeg_segments;
mod options;
mod pdf_embed;
mod png_colour;
mod png_decoder;
mod png_exif;
mod png_phys;
mod png_profile;
mod psd;
mod qoi;
mod raw_preview;
mod resolution;
mod svg;
#[cfg(test)]
mod tiff_float_spare_tests;
mod tiff_pages;
mod verify;

pub use charge::{set_charge_source, ChargeShortfall};
pub use count_text::{counted, grouped};
pub use decode::{
    decode_for_inspection, decode_from_memory, decode_from_path, inspect_summary, page_frame,
    pnm_output_extension, read_header_from_memory, read_header_from_path, read_summary_from_path,
    DecodedImage, HeaderSummary, InspectSummary, PageFrame, RawPreview,
};
pub use encode::{
    encode, encode_icon_set, encode_reporting, encode_to_memory, encode_to_path, profile_dropped,
    JpegFit,
};
pub use error::{ImageAxis, ImageError, ImageMemoryDetail};
pub use extensions::{DECODE_EXTENSIONS, ENCODE_EXTENSIONS};
pub use failure_text::{
    checksum_mismatch_chunk, damaged_text, decode_failure_text, empty_axis_text, is_read_failure,
    os_failure_text, own_io_text,
};
pub use format::{
    check_target_dimensions, ColorType, DecodeFormat, EncodeFormat, WEBP_MAX_DIMENSION,
};
pub use frames::{
    decode_frame, decode_frames, frame_count, frame_count_for_inspection, frame_count_from_headers,
    frame_decode_concurrency, frame_layouts, FrameLayout,
};
pub use guard::{
    set_address_space_source, set_advised_files_source, set_concurrent_files_source,
    set_encode_target_source, set_memory_budget_source, set_total_budget_source,
    usable_address_space, ImageHeader, ADDRESS_SPACE_OVERHEAD_BYTES, DECODE_PEAK_MULTIPLE,
    MAX_BUDGET_DECODE_ALLOC_BYTES, MAX_DECODE_ALLOC_BYTES, MAX_IMAGE_DECODE_BYTES,
    MAX_IMAGE_DIMENSION,
};
pub use icon::MAX_ICON_ENTRIES;
pub use options::{ImageOptions, PngPreset, DEFAULT_QUALITY, MAX_QUALITY, MIN_QUALITY};
pub use pdf_embed::{copy_jpeg_stream, jpeg_stream, JpegStream, PdfColor, PdfRaster};
pub use png_colour::png_colour_tag_changes_reading;
pub use raw_preview::{
    MAX_INPUT_BYTES as MAX_RAW_INPUT_BYTES, MAX_PREVIEW_BYTES as MAX_RAW_PREVIEW_BYTES,
    RAW_EXTENSIONS,
};
pub use resolution::{read_resolution, Resolution};
pub use svg::{
    decode_svg_cancellable, decode_svg_sized_cancellable, in_contained_svg_step, svg_picture,
    svg_picture_sized, PictureReason, RasterKind, SvgIgnored, SvgPicture, SvgSize, VectorObject,
    VectorPicture, MAX_RASTERISED_PARTS, MAX_SVG_BYTES, MAX_SVG_PICTURES,
    MAX_SVG_PICTURE_HREF_BYTES, MAX_SVG_PICTURE_PIXELS, MAX_SVG_SCALE_MILLI,
    MAX_VECTOR_CONTENT_BYTES, MAX_VECTOR_OBJECTS, MIN_SVG_SCALE_MILLI, SVG_DPI,
};
pub use verify::{check_encoded, verification_level, verify_encoded, VerificationLevel};

pub(crate) use extensions::{extension_sentence, unsupported_input};
pub(crate) use failure_text::{authored, ends_early, invalid_image, own_io};

#[cfg(test)]
use std::path::Path;

#[cfg(test)]
mod tests;
