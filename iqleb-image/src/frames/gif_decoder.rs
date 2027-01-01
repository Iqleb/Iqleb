use std::io::{Read, Seek};

use gif::{ColorOutput, DisposalMethod};
use image::error::{DecodingError, ParameterError, ParameterErrorKind};
use image::{
    ColorType, Delay, Frame, Frames, ImageDecoder, ImageError, ImageFormat, ImageResult,
    LimitSupport, Limits, Rgba, RgbaImage,
};

use super::count::gif_error;

pub(crate) struct GifDecoder<R: Read> {
    reader: gif::Decoder<R>,
    width: u32,
    height: u32,
    largest_frame: u64,
    limits: Limits,
}

#[derive(Clone, Copy)]
struct Placement {
    left: u32,
    top: u32,
    width: u32,
    height: u32,
    interlaced: bool,
    dispose: DisposalMethod,
    delay: u16,
}

struct Composited<R: Read> {
    decoder: GifDecoder<R>,
    previous: Option<RgbaImage>,
    ended: bool,
}

fn refusal(message: &'static str) -> ImageError {
    ImageError::Decoding(DecodingError::new(ImageFormat::Gif.into(), message))
}

fn no_image() -> ImageError {
    crate::authored(ImageFormat::Gif, "the file holds no image")
}

fn skip(bytes: &mut impl Iterator<Item = u8>, count: usize) -> bool {
    (0..count).all(|_| bytes.next().is_some())
}

fn trailer_before_any_image(reader: impl Read) -> bool {
    let mut bytes = std::io::BufReader::new(reader)
        .bytes()
        .map_while(Result::ok);
    let Some(flags) = skip(&mut bytes, 10).then(|| bytes.next()).flatten() else {
        return false;
    };
    skip(&mut bytes, 2)
        && (flags & 0x80 == 0 || skip(&mut bytes, 3 << ((flags & 7) + 1)))
        && bytes.next() == Some(0x3B)
}

fn canvas<R: Read + Seek>(reader: &mut R) -> ImageResult<(u32, u32, u64)> {
    let mut options = gif::DecodeOptions::new();
    options.skip_frame_decoding(true);
    let mut walker = match options.read_info(&mut *reader) {
        Err(gif::DecodingError::UnexpectedEof) => {
            reader.rewind()?;
            return Err(if trailer_before_any_image(reader) {
                no_image()
            } else {
                gif_error(gif::DecodingError::UnexpectedEof)
            });
        }
        walker => walker.map_err(gif_error)?,
    };
    let mut size = (u32::from(walker.width()), u32::from(walker.height()), 0);
    let mut frames = 0usize;
    loop {
        match walker.next_frame_info() {
            Ok(Some(frame)) => {
                frames += 1;
                size.0 = size.0.max(u32::from(frame.left) + u32::from(frame.width));
                size.1 = size.1.max(u32::from(frame.top) + u32::from(frame.height));
                size.2 = size.2.max(u64::from(frame.width) * u64::from(frame.height));
            }
            Ok(None) if frames == 0 => return Err(no_image()),
            _ => return Ok(size),
        }
    }
}

fn deinterlaced(stored: &[u8], row_len: usize, height: usize) -> Vec<u8> {
    let mut rows = vec![0; stored.len()];
    let order = [(0, 8), (4, 8), (2, 4), (1, 2)]
        .into_iter()
        .flat_map(|(start, step)| (start..height).step_by(step));
    for (stored_row, row) in order.enumerate() {
        rows[row * row_len..][..row_len]
            .copy_from_slice(&stored[stored_row * row_len..][..row_len]);
    }
    rows
}

impl<R: Read + Seek> GifDecoder<R> {
    pub(crate) fn new(mut reader: R) -> ImageResult<Self> {
        let (width, height, largest_frame) = canvas(&mut reader)?;
        if width == 0 || height == 0 {
            return Err(crate::authored(
                ImageFormat::Gif,
                "the logical screen is empty",
            ));
        }
        reader.rewind()?;
        let mut options = gif::DecodeOptions::new();
        options.set_color_output(ColorOutput::RGBA);
        Ok(GifDecoder {
            reader: options.read_info(reader).map_err(gif_error)?,
            width,
            height,
            largest_frame,
            limits: Limits::no_limits(),
        })
    }

    pub(crate) fn composition_bytes(&self) -> u64 {
        let canvas = u64::from(self.width) * u64::from(self.height);
        u64::from(ColorType::Rgba8.bytes_per_pixel()) * (canvas + self.largest_frame)
    }

    fn next_placement(&mut self) -> ImageResult<Option<Placement>> {
        Ok(self
            .reader
            .next_frame_info()
            .map_err(gif_error)?
            .map(|frame| Placement {
                left: u32::from(frame.left),
                top: u32::from(frame.top),
                width: u32::from(frame.width),
                height: u32::from(frame.height),
                interlaced: frame.interlaced,
                dispose: frame.dispose,
                delay: frame.delay,
            }))
    }

    fn pixels(&mut self, placement: Placement) -> ImageResult<RgbaImage> {
        let mut pixels = vec![0; self.reader.buffer_size()];
        if !self.reader.fill_buffer(&mut pixels).map_err(gif_error)? {
            return Err(refusal("image truncated"));
        }
        if placement.interlaced {
            pixels = deinterlaced(
                &pixels,
                placement.width as usize * 4,
                placement.height as usize,
            );
        }
        RgbaImage::from_raw(placement.width, placement.height, pixels)
            .ok_or_else(|| refusal("frame dimensions are too large"))
    }

    pub(crate) fn into_frames<'a>(self) -> Frames<'a>
    where
        R: 'a,
    {
        Frames::new(Box::new(Composited {
            decoder: self,
            previous: None,
            ended: false,
        }))
    }
}

impl<R: Read + Seek> ImageDecoder for GifDecoder<R> {
    fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn color_type(&self) -> ColorType {
        ColorType::Rgba8
    }

    fn set_limits(&mut self, limits: Limits) -> ImageResult<()> {
        limits.check_support(&LimitSupport::default())?;
        limits.check_dimensions(self.width, self.height)?;
        self.limits = limits;
        Ok(())
    }

    fn read_image(mut self, buf: &mut [u8]) -> ImageResult<()> {
        let Some(placement) = self.next_placement()? else {
            return Err(ImageError::Parameter(ParameterError::from_kind(
                ParameterErrorKind::NoMoreData,
            )));
        };
        let row_len = self.width as usize * 4;
        if !placement.interlaced
            && placement.left == 0
            && placement.width == self.width
            && placement.top + placement.height <= self.height
        {
            let (above, rest) = buf.split_at_mut(placement.top as usize * row_len);
            let (rows, below) = rest.split_at_mut(placement.height as usize * row_len);
            above.fill(0);
            below.fill(0);
            return match self.reader.fill_buffer(rows).map_err(gif_error)? {
                true => Ok(()),
                false => Err(refusal("image truncated")),
            };
        }
        let pixels = self.pixels(placement)?;
        buf.fill(0);
        for (row, line) in pixels.chunks(placement.width as usize * 4).enumerate() {
            let start = (placement.top as usize + row) * row_len + placement.left as usize * 4;
            buf[start..][..line.len()].copy_from_slice(line);
        }
        Ok(())
    }

    fn icc_profile(&mut self) -> ImageResult<Option<Vec<u8>>> {
        Ok(self.reader.icc_profile().map(Vec::from))
    }

    fn xmp_metadata(&mut self) -> ImageResult<Option<Vec<u8>>> {
        Ok(self.reader.xmp_metadata().map(Vec::from))
    }

    fn read_image_boxed(self: Box<Self>, buf: &mut [u8]) -> ImageResult<()> {
        (*self).read_image(buf)
    }
}

fn blend_and_dispose(dispose: DisposalMethod, previous: &mut Rgba<u8>, current: &mut Rgba<u8>) {
    if current.0[3] == 0 {
        *current = *previous;
    }
    match dispose {
        DisposalMethod::Any | DisposalMethod::Keep => *previous = *current,
        DisposalMethod::Background => *previous = Rgba([0, 0, 0, 0]),
        DisposalMethod::Previous => {}
    }
}

impl<R: Read + Seek> Composited<R> {
    fn compose(&mut self) -> ImageResult<Option<Frame>> {
        let (width, height) = self.decoder.dimensions();
        if self.previous.is_none() {
            self.decoder
                .limits
                .reserve_buffer(width, height, ColorType::Rgba8)?;
            self.previous = Some(RgbaImage::new(width, height));
        }
        let Some(placement) = self.decoder.next_placement()? else {
            return Ok(None);
        };
        self.decoder.limits.clone().reserve_buffer(
            placement.width,
            placement.height,
            ColorType::Rgba8,
        )?;
        let pixels = self.decoder.pixels(placement)?;
        let Some(previous) = self.previous.as_mut() else {
            return Ok(None);
        };
        let composited = RgbaImage::from_fn(width, height, |x, y| {
            let previous_pixel = previous.get_pixel_mut(x, y);
            match (x.checked_sub(placement.left), y.checked_sub(placement.top)) {
                (Some(frame_x), Some(frame_y))
                    if frame_x < placement.width && frame_y < placement.height =>
                {
                    let mut pixel = *pixels.get_pixel(frame_x, frame_y);
                    blend_and_dispose(placement.dispose, previous_pixel, &mut pixel);
                    pixel
                }
                _ => *previous_pixel,
            }
        });
        let delay = Delay::from_numer_denom_ms(u32::from(placement.delay) * 10, 1);
        Ok(Some(Frame::from_parts(composited, 0, 0, delay)))
    }
}

impl<R: Read + Seek> Iterator for Composited<R> {
    type Item = ImageResult<Frame>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.ended {
            return None;
        }
        let composed = self.compose().transpose();
        if matches!(composed, Some(Err(_))) {
            self.ended = true;
        }
        composed
    }
}
