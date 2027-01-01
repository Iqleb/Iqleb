use std::io::{BufRead, Seek};

use image::error::{
    DecodingError, LimitError, LimitErrorKind, ParameterError, ParameterErrorKind,
    UnsupportedError, UnsupportedErrorKind,
};
use image::{
    AnimationDecoder, ColorType, Delay, DynamicImage, ExtendedColorType, Frame, Frames,
    GenericImage, ImageBuffer, ImageDecoder, ImageError, ImageFormat, ImageResult, LimitSupport,
    Limits, Luma, RgbaImage,
};

pub(crate) struct PngDecoder<R: BufRead + Seek> {
    color_type: ColorType,
    reader: png::Reader<R>,
    limits: Limits,
}

impl<R: BufRead + Seek> PngDecoder<R> {
    pub(crate) fn new(r: R) -> ImageResult<PngDecoder<R>> {
        Self::with_limits(r, Limits::no_limits())
    }

    pub(crate) fn with_limits(r: R, limits: Limits) -> ImageResult<PngDecoder<R>> {
        limits.check_support(&LimitSupport::default())?;

        let max_bytes = usize::try_from(limits.max_alloc.unwrap_or(u64::MAX)).unwrap_or(usize::MAX);
        let mut options = png::DecodeOptions::default();
        options.set_ignore_adler32(false);
        let mut decoder = png::Decoder::new_with_options(r, options);
        decoder.set_limits(png::Limits { bytes: max_bytes });
        decoder.set_ignore_text_chunk(false);

        let info = decoder.read_header_info().map_err(from_png)?;
        limits.check_dimensions(info.width, info.height)?;

        decoder.set_transformations(png::Transformations::EXPAND);
        let reader = decoder.read_info().map_err(from_png)?;
        let (color_type, bits) = reader.output_color_type();
        let color_type = match (color_type, bits) {
            (png::ColorType::Grayscale, png::BitDepth::Eight) => ColorType::L8,
            (png::ColorType::Grayscale, png::BitDepth::Sixteen) => ColorType::L16,
            (png::ColorType::GrayscaleAlpha, png::BitDepth::Eight) => ColorType::La8,
            (png::ColorType::GrayscaleAlpha, png::BitDepth::Sixteen) => ColorType::La16,
            (png::ColorType::Rgb, png::BitDepth::Eight) => ColorType::Rgb8,
            (png::ColorType::Rgb, png::BitDepth::Sixteen) => ColorType::Rgb16,
            (png::ColorType::Rgba, png::BitDepth::Eight) => ColorType::Rgba8,
            (png::ColorType::Rgba, png::BitDepth::Sixteen) => ColorType::Rgba16,
            (_, bits) => return Err(unsupported_color(ExtendedColorType::Unknown(bits as u8))),
        };

        Ok(PngDecoder {
            color_type,
            reader,
            limits,
        })
    }

    pub(crate) fn apng(self) -> ApngDecoder<R> {
        let info = self.reader.info();
        let remaining = match info.animation_control() {
            Some(actl) => actl.num_frames,
            None => 0,
        };
        let has_thumbnail = info.frame_control.is_none();
        ApngDecoder {
            inner: self,
            current: None,
            remaining,
            has_thumbnail,
        }
    }

    pub(crate) fn is_apng(&self) -> bool {
        self.reader.info().animation_control.is_some()
    }
}

fn unsupported_color(ect: ExtendedColorType) -> ImageError {
    ImageError::Unsupported(UnsupportedError::from_format_and_kind(
        ImageFormat::Png.into(),
        UnsupportedErrorKind::Color(ect),
    ))
}

impl<R: BufRead + Seek> ImageDecoder for PngDecoder<R> {
    fn dimensions(&self) -> (u32, u32) {
        self.reader.info().size()
    }

    fn color_type(&self) -> ColorType {
        self.color_type
    }

    fn icc_profile(&mut self) -> ImageResult<Option<Vec<u8>>> {
        Ok(self.reader.info().icc_profile.as_ref().map(|x| x.to_vec()))
    }

    fn exif_metadata(&mut self) -> ImageResult<Option<Vec<u8>>> {
        Ok(self
            .reader
            .info()
            .exif_metadata
            .as_ref()
            .map(|x| x.to_vec()))
    }

    fn read_image(mut self, buf: &mut [u8]) -> ImageResult<()> {
        assert_eq!(u64::try_from(buf.len()), Ok(self.total_bytes()));
        self.reader.next_frame(buf).map_err(from_png)?;
        let bpc = self.color_type().bytes_per_pixel() / self.color_type().channel_count();

        match bpc {
            1 => (),
            2 => buf.as_chunks_mut::<2>().0.iter_mut().for_each(|c| {
                *c = u16::from_be_bytes(*c).to_ne_bytes();
            }),
            _ => unreachable!(),
        }
        Ok(())
    }

    fn read_image_boxed(self: Box<Self>, buf: &mut [u8]) -> ImageResult<()> {
        (*self).read_image(buf)
    }

    fn set_limits(&mut self, limits: Limits) -> ImageResult<()> {
        limits.check_support(&LimitSupport::default())?;
        let info = self.reader.info();
        limits.check_dimensions(info.width, info.height)?;
        self.limits = limits;
        Ok(())
    }
}

pub(crate) struct ApngDecoder<R: BufRead + Seek> {
    inner: PngDecoder<R>,
    current: Option<RgbaImage>,
    remaining: u32,
    has_thumbnail: bool,
}

impl<R: BufRead + Seek> ApngDecoder<R> {
    fn read_raw_frame(&mut self) -> ImageResult<(Vec<u8>, Limits)> {
        let too_big =
            || ImageError::Limits(LimitError::from_kind(LimitErrorKind::InsufficientMemory));
        let (width, height) = self.inner.dimensions();
        let size = self.inner.reader.output_buffer_size().ok_or_else(too_big)?;
        let mut limits = self.inner.limits.clone();
        limits.reserve_usize(size)?;
        let row = width
            .checked_mul(u32::from(self.inner.color_type.bytes_per_pixel()))
            .filter(|&row| (row as usize).checked_mul(height as usize) == Some(size))
            .ok_or_else(too_big)?;
        let mut buffer = ImageBuffer::<Luma<u8>, Vec<u8>>::new(row, height).into_raw();
        self.inner
            .reader
            .next_frame(&mut buffer)
            .map_err(from_png)?;
        Ok((buffer, limits))
    }

    fn mix_next_frame(&mut self) -> Result<Option<&RgbaImage>, ImageError> {
        const COLOR_TYPE: ColorType = ColorType::Rgba8;

        if self.current.is_none() {
            let (width, height) = self.inner.dimensions();
            let limits = &mut self.inner.limits;
            limits.reserve_buffer(width, height, COLOR_TYPE)?;
            limits.reserve_buffer(width, height, COLOR_TYPE)?;
            self.current = Some(RgbaImage::new(width, height));
        }

        self.remaining = match self.remaining.checked_sub(1) {
            None => return Ok(None),
            Some(next) => next,
        };

        let remaining = self.remaining;
        self.remaining = 0;

        if self.has_thumbnail {
            self.read_raw_frame()?;
            self.has_thumbnail = false;
        }

        let (buffer, mut limits) = self.read_raw_frame()?;
        let fc = self.inner.reader.info().frame_control().unwrap();
        let (w, h) = (fc.width, fc.height);
        limits.reserve_buffer(w, h, COLOR_TYPE)?;
        let source = match self.inner.color_type {
            ColorType::L8 => DynamicImage::ImageLuma8(ImageBuffer::from_raw(w, h, buffer).unwrap()),
            ColorType::La8 => {
                DynamicImage::ImageLumaA8(ImageBuffer::from_raw(w, h, buffer).unwrap())
            }
            ColorType::Rgb8 => {
                DynamicImage::ImageRgb8(ImageBuffer::from_raw(w, h, buffer).unwrap())
            }
            ColorType::Rgba8 => {
                DynamicImage::ImageRgba8(ImageBuffer::from_raw(w, h, buffer).unwrap())
            }
            _ => unreachable!("16-bit apng not yet support"),
        }
        .into_rgba8();

        let current = self.current.as_mut().unwrap();
        current
            .copy_from(&source, fc.x_offset, fc.y_offset)
            .expect("Invalid png image not detected in png");

        self.remaining = remaining;

        Ok(self.current.as_ref())
    }
}

impl<'a, R: BufRead + Seek + 'a> AnimationDecoder<'a> for ApngDecoder<R> {
    fn into_frames(self) -> Frames<'a> {
        struct FrameIterator<R: BufRead + Seek>(ApngDecoder<R>);

        impl<R: BufRead + Seek> Iterator for FrameIterator<R> {
            type Item = ImageResult<Frame>;

            fn next(&mut self) -> Option<Self::Item> {
                let image = match self.0.mix_next_frame() {
                    Ok(Some(image)) => image.clone(),
                    Ok(None) => return None,
                    Err(err) => return Some(Err(err)),
                };

                let info = self.0.inner.reader.info();
                let fc = info.frame_control().unwrap();
                let num = u32::from(fc.delay_num) * 1_000u32;
                let denom = match fc.delay_den {
                    0 => 100,
                    d => u32::from(d),
                };
                let delay = Delay::from_numer_denom_ms(num, denom);
                Some(Ok(Frame::from_parts(image, 0, 0, delay)))
            }
        }

        Frames::new(Box::new(FrameIterator(self)))
    }
}

fn from_png(err: png::DecodingError) -> ImageError {
    use png::DecodingError::*;
    match err {
        IoError(err) => ImageError::IoError(err),
        err @ Format(_) => ImageError::Decoding(DecodingError::new(ImageFormat::Png.into(), err)),
        err @ Parameter(_) => ImageError::Parameter(ParameterError::from_kind(
            ParameterErrorKind::Generic(err.to_string()),
        )),
        LimitsExceeded => {
            ImageError::Limits(LimitError::from_kind(LimitErrorKind::InsufficientMemory))
        }
    }
}

pub(crate) fn is_adler32_mismatch(source: &ImageError) -> bool {
    let ImageError::Decoding(error) = source else {
        return false;
    };
    error.format_hint() == image::error::ImageFormatHint::Exact(ImageFormat::Png)
        && error
            .to_string()
            .contains("Corrupt deflate stream. WrongChecksum")
}
