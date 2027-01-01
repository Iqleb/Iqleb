use std::io::{BufReader, Read, Seek};
use std::path::Path;

use image::codecs::webp::WebPDecoder;
use image::metadata::Orientation;
use image::{AnimationDecoder, ColorType, DynamicImage, Frame, ImageDecoder, ImageFormat};

use super::gif_decoder::GifDecoder;
use super::{apng, open, webp};
use crate::gif_extensions::StrayBytes;
use crate::iccp;
use crate::png_decoder::PngDecoder;
use crate::png_exif;
use crate::resolution::{read_resolution_as, Resolution};
use crate::{guard, DecodeFormat, ImageError};

fn oriented(frame: Frame, orientation: Orientation) -> Frame {
    if orientation == Orientation::NoTransforms {
        return frame;
    }
    let mut image = DynamicImage::ImageRgba8(frame.into_buffer());
    image.apply_orientation(orientation);
    Frame::new(image.into_rgba8())
}

pub(super) fn with_frames<T>(
    path: &Path,
    run: impl FnOnce(&mut FrameStream<'_>, Tags) -> Result<T, ImageError>,
) -> Result<Option<T>, ImageError> {
    with_frames_reaching(path, 0, run)
}

#[cfg(test)]
thread_local! {
    pub(super) static COMPOSITED_FRAMES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

struct Capped<'a, 'b> {
    inner: &'a mut FrameStream<'b>,
    path: &'a str,
    size: (u32, u32),
    seen: usize,
    refused: bool,
}

impl Iterator for Capped<'_, '_> {
    type Item = Result<Frame, ImageError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.refused {
            return None;
        }
        let frame = self.inner.next()?;
        #[cfg(test)]
        COMPOSITED_FRAMES.set(COMPOSITED_FRAMES.get() + 1);
        let reach = guard::check_animation_reach(self.path, self.seen, self.size.0, self.size.1);
        self.seen += 1;
        match reach {
            Ok(()) => Some(frame),
            Err(refusal) => {
                self.refused = true;
                Some(Err(refusal))
            }
        }
    }
}

fn capped<T>(
    path: &str,
    size: (u32, u32),
    reach: usize,
    frames: &mut FrameStream<'_>,
    tags: Tags,
    run: impl FnOnce(&mut FrameStream<'_>, Tags) -> Result<T, ImageError>,
) -> Result<T, ImageError> {
    if let Some(last) = reach.checked_sub(1) {
        guard::check_animation_reach(path, last, size.0, size.1)?;
    }
    let mut capped = Capped {
        inner: frames,
        path,
        size,
        seen: 0,
        refused: false,
    };
    run(&mut capped, tags)
}

pub(super) fn with_frames_reaching<T>(
    path: &Path,
    reach: usize,
    run: impl FnOnce(&mut FrameStream<'_>, Tags) -> Result<T, ImageError>,
) -> Result<Option<T>, ImageError> {
    let format = DecodeFormat::from_path(path)?;
    if !matches!(
        format,
        DecodeFormat::Gif | DecodeFormat::Webp | DecodeFormat::Png
    ) {
        return Ok(None);
    }
    let (display, mut reader) = open(path)?;
    let invalid = |source: image::ImageError| crate::invalid_image(&display, format, source);

    match format {
        DecodeFormat::Gif => {
            let strays = reader.get_ref().strays();
            let mut decoder = GifDecoder::new(reader).map_err(&invalid)?;
            let extra = decoder.composition_bytes();
            guarded(&mut decoder, &display, ImageFormat::Gif, extra, &invalid)?;
            let size = decoder.dimensions();
            let needed = decoder.total_bytes() + decoder.composition_bytes();
            let gif_refusal = |source: image::ImageError| {
                guard::sized_limit_rejection(
                    source,
                    &display,
                    &invalid,
                    guard::Decoding::Frames(ImageFormat::Gif),
                    needed,
                    None,
                )
            };
            capped(
                &display,
                size,
                reach,
                &mut decoder.into_frames().map(|f| f.map_err(&gif_refusal)),
                (None, None, None, Some(strays), false),
                run,
            )
            .map(Some)
        }
        DecodeFormat::Webp => {
            let extra = guard::animated_webp_extra_bytes(&mut reader, &display)?;
            let mut decoder = WebPDecoder::new(&mut reader).map_err(&invalid)?;
            if !decoder.has_animation() {
                return Ok(None);
            }
            guarded(&mut decoder, &display, ImageFormat::WebP, extra, &invalid)?;
            let icc = guard::read_icc_profile(&mut decoder);
            let orientation = guard::exif_orientation(&mut decoder)
                .map_err(|e| guard::limit_rejection(e, &display, &invalid))?;
            let camera_data = guard::holds_camera_data(&mut decoder);
            let (width, height) = decoder.dimensions();
            let has_alpha = decoder.color_type().has_alpha();
            crate::integrity::check_webp(&mut reader).map_err(&invalid)?;
            guard::check_animated_webp_decode(&mut reader, &display, &invalid)?;
            let frames = webp::Frames::new(reader, width, height, has_alpha)
                .map_err(|e| guard::charge_rejection(e, &display, &invalid))?;
            capped(
                &display,
                (width, height),
                reach,
                &mut frames.map(|f| {
                    f.map(|frame| oriented(frame, orientation))
                        .map_err(|e| guard::charge_rejection(e, &display, &invalid))
                }),
                (icc, None, None, None, camera_data),
                run,
            )
            .map(Some)
        }
        DecodeFormat::Png => {
            guard::check_declared_axes(&mut reader, &display, Some(ImageFormat::Png))?;
            guard::check_animation_control(&mut reader, &display, Some(ImageFormat::Png), invalid)?;
            let controls = apng::Controls::default();
            let spliced = iccp::without_oversized_iccp(reader)
                .map_err(|e| invalid(image::ImageError::IoError(e)))?;
            let mut decoder = PngDecoder::new(BufReader::new(apng::Rewriting::new(
                spliced,
                controls.clone(),
            )))
            .map_err(&invalid)?;
            if !decoder.is_apng() {
                return Ok(None);
            }
            let size = decoder.dimensions();
            let needed = guard::apng_decode_bytes(size.0, size.1, decoder.color_type());
            let extra = needed - guard::estimated_decode_bytes(size.0, size.1);
            guarded(&mut decoder, &display, ImageFormat::Png, extra, &invalid)?;
            let icc = guard::read_icc_profile(&mut decoder);
            let refusal = |source: image::ImageError| {
                guard::sized_limit_rejection(
                    source,
                    &display,
                    &invalid,
                    guard::Decoding::Frames(ImageFormat::Png),
                    needed,
                    None,
                )
            };
            let mut orientation = guard::exif_orientation(&mut decoder)
                .map_err(|e| guard::limit_rejection(e, &display, &invalid))?;
            let mut camera_data = guard::holds_camera_data(&mut decoder);
            let read_error = |source| ImageError::Read {
                path: display.clone(),
                source,
            };
            if orientation == Orientation::NoTransforms {
                let (_, mut again) = open(path)?;
                let trailing = png_exif::trailing_exif(&mut again).map_err(read_error)?;
                orientation = trailing.orientation.unwrap_or(orientation);
                camera_data |= trailing.camera_data;
            }
            let resolution = read_resolution_as(path, DecodeFormat::Png, 0)
                .map(|found| found.oriented(orientation));
            let (_, mut reader) = open(path)?;
            let mut header = [0u8; 29];
            reader.read_exact(&mut header).map_err(read_error)?;
            reader.rewind().map_err(read_error)?;
            let reduced_from = Some(decoder.color_type()).filter(|color| {
                matches!(
                    color,
                    ColorType::L16 | ColorType::La16 | ColorType::Rgb16 | ColorType::Rgba16
                )
            });
            if reduced_from.is_some() {
                guard::check_wide_frame_decode(&decoder, &display, &invalid)?;
            }
            if header[28] == 1 || reduced_from.is_some() {
                controls.borrow_mut().clear();
                let wide = apng::Wide::new(reader, controls.clone()).map_err(&invalid)?;
                let frames = apng::Frames::new(wide, controls, size);
                return capped(
                    &display,
                    size,
                    reach,
                    &mut frames.map(|f| {
                        f.map(|frame| oriented(frame, orientation))
                            .map_err(|e| guard::charge_rejection(e, &display, &invalid))
                    }),
                    (icc, reduced_from, resolution, None, camera_data),
                    run,
                )
                .map(Some);
            }
            let frames = apng::Frames::new(decoder.apng().into_frames(), controls, size);
            capped(
                &display,
                size,
                reach,
                &mut frames.map(|f| {
                    f.map(|frame| oriented(frame, orientation))
                        .map_err(&refusal)
                }),
                (icc, None, resolution, None, camera_data),
                run,
            )
            .map(Some)
        }
        other => unreachable!("with_frames reached the single-frame format {other:?}"),
    }
}

pub(super) type Tags = (
    Option<Vec<u8>>,
    Option<ColorType>,
    Option<Resolution>,
    Option<StrayBytes>,
    bool,
);

pub(super) type FrameStream<'a> = dyn Iterator<Item = Result<Frame, ImageError>> + 'a;

pub(super) fn guarded<D: ImageDecoder>(
    decoder: &mut D,
    source: &str,
    format: ImageFormat,
    composition: u64,
    invalid: &impl Fn(image::ImageError) -> ImageError,
) -> Result<(), ImageError> {
    let (width, height) = decoder.dimensions();
    guard::check_dimensions(source, width, height)?;
    let decoding = guard::Decoding::Frames(format);
    let mut limits = guard::decode_limits_for(decoding);
    let estimate = guard::estimated_decode_bytes(width, height);
    let needed = estimate.saturating_add(composition);
    limits
        .reserve(estimate)
        .map_err(|e| guard::sized_limit_rejection(e, source, invalid, decoding, needed, None))?;
    guard::note_decode_charge(decoding, needed);
    decoder
        .set_limits(limits)
        .map_err(|e| guard::limit_rejection(e, source, invalid))
}
