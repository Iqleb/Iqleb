use std::io::{self, Cursor, Read, Seek};

use crate::charge::charged_read_to_end;
use image::codecs::webp::WebPDecoder;
use image::error::{DecodingError, ImageFormatHint};
use image::{DynamicImage, Frame, ImageError, ImageFormat, ImageResult, Rgba, RgbaImage};

pub(super) struct Frames<R> {
    chunks: R,
    end: u64,
    canvas: RgbaImage,
    has_alpha: bool,
    previous: Option<Drawn>,
}

#[derive(Clone, Copy, PartialEq)]
struct Rect {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

#[derive(Clone, Copy)]
struct Drawn {
    rect: Rect,
    dispose: bool,
    key_frame: bool,
}

impl<R: Read + Seek> Frames<R> {
    pub(super) fn new(
        mut chunks: R,
        width: u32,
        height: u32,
        has_alpha: bool,
    ) -> ImageResult<Self> {
        let end = riff_end(&mut chunks)?;
        Ok(Frames {
            chunks,
            end,
            canvas: RgbaImage::new(width, height),
            has_alpha,
            previous: None,
        })
    }

    fn draw(&mut self, anmf: &[u8]) -> ImageResult<()> {
        let canvas = Rect {
            x: 0,
            y: 0,
            width: self.canvas.width(),
            height: self.canvas.height(),
        };
        let located = locate(anmf, canvas.width, canvas.height)?;
        let Located {
            rect,
            features,
            has_alpha,
            data,
        } = located;
        let frame = decode(rect, features, data)?;
        let dispose = anmf[15] & 1 != 0;
        let blend = anmf[15] & 2 == 0;
        let key_frame = self.previous.is_none_or(|previous| {
            ((!has_alpha || !blend) && rect == canvas)
                || (previous.dispose && (previous.key_frame || previous.rect == canvas))
        });
        let disposed = self
            .previous
            .filter(|previous| previous.dispose)
            .map(|previous| previous.rect);
        if key_frame {
            self.canvas.fill(0);
        } else if let Some(disposed) = disposed {
            for y in disposed.y..disposed.y + disposed.height {
                for x in disposed.x..disposed.x + disposed.width {
                    self.canvas.put_pixel(x, y, Rgba([0; 4]));
                }
            }
        }
        for (x, y, &source) in frame.enumerate_pixels() {
            let (x, y) = (rect.x + x, rect.y + y);
            let pixel = self.canvas.get_pixel_mut(x, y);
            let copy = key_frame
                || !blend
                || source[3] == 255
                || disposed.is_some_and(|disposed| disposed.contains(x, y));
            *pixel = if copy { source } else { over(source, *pixel) };
        }
        self.previous = Some(Drawn {
            rect,
            dispose,
            key_frame,
        });
        Ok(())
    }

    fn frame(&self) -> Frame {
        let mut frame = self.canvas.clone();
        if !self.has_alpha {
            frame.pixels_mut().for_each(|pixel| pixel[3] = 255);
        }
        Frame::new(frame)
    }
}

impl<R: Read + Seek> Iterator for Frames<R> {
    type Item = ImageResult<Frame>;

    fn next(&mut self) -> Option<Self::Item> {
        let anmf = next_anmf(&mut self.chunks, self.end).transpose()?;
        Some(
            anmf.map_err(ImageError::from)
                .and_then(|anmf| self.draw(&anmf))
                .map(|()| self.frame()),
        )
    }
}

struct Located<'a> {
    rect: Rect,
    features: u8,
    has_alpha: bool,
    data: &'a [u8],
}

pub(crate) fn animated_canvas(mut webp: impl Read + Seek) -> Option<(u32, u32, bool)> {
    let mut head = [0; 30];
    webp.rewind().ok()?;
    webp.read_exact(&mut head).ok()?;
    if head[12..16] != *b"VP8X" || head[20] & 2 == 0 {
        return None;
    }
    let end = riff_end(&mut webp).ok()?;
    let mut lossy_alpha = false;
    while let Ok(Some(anmf)) = next_anmf(&mut webp, end) {
        lossy_alpha |= anmf.get(16..20) == Some(b"ALPH");
    }
    Some((u24(&head[24..]) + 1, u24(&head[27..]) + 1, lossy_alpha))
}

pub(super) fn count_anmf<R: Read + Seek>(
    mut chunks: R,
    width: u32,
    height: u32,
) -> ImageResult<usize> {
    let end = riff_end(&mut chunks)?;
    let mut count = 0;
    while let Some(anmf) = next_anmf(&mut chunks, end)? {
        let Located {
            rect,
            features,
            data,
            ..
        } = locate(&anmf, width, height)?;
        check_vp8_size(Cursor::new(still(rect, features, data)))?;
        count += 1;
    }
    Ok(count)
}

fn riff_end<R: Read + Seek>(chunks: &mut R) -> io::Result<u64> {
    let mut riff = [0; 12];
    chunks.rewind()?;
    chunks.read_exact(&mut riff)?;
    Ok(u64::from(u32::from_le_bytes([riff[4], riff[5], riff[6], riff[7]])) + 8)
}

fn next_anmf<R: Read + Seek>(chunks: &mut R, end: u64) -> io::Result<Option<Vec<u8>>> {
    loop {
        if chunks.stream_position()? >= end {
            return Ok(None);
        }
        let mut header = [0; 8];
        if let Err(error) = chunks.read_exact(&mut header) {
            return match error.kind() {
                io::ErrorKind::UnexpectedEof => Ok(None),
                _ => Err(error),
            };
        }
        let size = u64::from(u32::from_le_bytes([
            header[4], header[5], header[6], header[7],
        ]));
        let padded = size + size % 2;
        if !header.starts_with(b"ANMF") {
            io::copy(&mut (&mut *chunks).take(padded), &mut io::sink())?;
            continue;
        }
        let payload = charged_read_to_end(&mut *chunks, "animated WebP frame", padded)?;
        if payload.len() < 16 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        return Ok(Some(payload));
    }
}

fn locate(anmf: &[u8], canvas_width: u32, canvas_height: u32) -> ImageResult<Located<'_>> {
    let (header, data) = anmf.split_at(16);
    let [x, y, width, height] =
        [0, 3, 6, 9].map(|at| u32::from_le_bytes([header[at], header[at + 1], header[at + 2], 0]));
    let rect = Rect {
        x: 2 * x,
        y: 2 * y,
        width: width + 1,
        height: height + 1,
    };
    if rect.x + rect.width > canvas_width || rect.y + rect.height > canvas_height {
        return Err(malformed("Frame outside image".to_string()));
    }
    let (features, has_alpha) = match data.get(..4) {
        Some(b"VP8 ") => (0, false),
        Some(b"VP8L") => (0x10, data.get(12).is_some_and(|bits| bits & 0x10 != 0)),
        Some(b"ALPH") => (0x10, true),
        fourcc => {
            let fourcc = fourcc.unwrap_or(data);
            return Err(malformed(format!("Invalid Chunk header: {fourcc:x?}")));
        }
    };
    Ok(Located {
        rect,
        features,
        has_alpha,
        data,
    })
}

impl Rect {
    fn contains(self, x: u32, y: u32) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }
}

fn malformed(message: String) -> ImageError {
    ImageError::Decoding(DecodingError::new(
        ImageFormatHint::Exact(ImageFormat::WebP),
        message,
    ))
}

fn still(rect: Rect, features: u8, data: &[u8]) -> Vec<u8> {
    let [width, height] = [rect.width, rect.height].map(|side| (side - 1).to_le_bytes());
    [
        b"RIFF".as_slice(),
        &((data.len() + 22) as u32).to_le_bytes(),
        b"WEBP",
        b"VP8X",
        &10u32.to_le_bytes(),
        &[features, 0, 0, 0],
        &width[..3],
        &height[..3],
        data,
    ]
    .concat()
}

fn decode(rect: Rect, features: u8, data: &[u8]) -> ImageResult<RgbaImage> {
    let still = still(rect, features, data);
    check_vp8_size(Cursor::new(&still))?;
    Ok(DynamicImage::from_decoder(WebPDecoder::new(Cursor::new(still))?)?.into_rgba8())
}

pub(crate) fn check_vp8_size(mut webp: impl Read + Seek) -> ImageResult<()> {
    match vp8_size_differs(&mut webp) {
        Ok(true) => Err(malformed("Inconsistent image sizes".to_string())),
        _ => Ok(()),
    }
}

fn vp8_size_differs(webp: &mut (impl Read + Seek)) -> io::Result<bool> {
    let mut head = [0; 30];
    webp.read_exact(&mut head)?;
    if head[12..16] != *b"VP8X" {
        return Ok(false);
    }
    let animated = head[20] & 2 != 0;
    let mut size = [u24(&head[24..]) + 1, u24(&head[27..]) + 1];
    webp.seek_relative(padded(&head[12..]) - 10)?;
    let mut chunk = [0; 8];
    loop {
        webp.read_exact(&mut chunk)?;
        match &chunk[..4] {
            b"ANMF" if animated => {
                let mut frame = [0; 24];
                webp.read_exact(&mut frame)?;
                size = [u24(&frame[6..]) + 1, u24(&frame[9..]) + 1];
                if frame[16..20] == *b"ALPH" {
                    webp.seek_relative(padded(&frame[16..]))?;
                    webp.read_exact(&mut chunk)?;
                }
                break;
            }
            b"VP8 " | b"VP8L" if !animated => break,
            _ => webp.seek_relative(padded(&chunk))?,
        }
    }
    let mut header = [0; 10];
    webp.read_exact(&mut header)?;
    let [tag, _, _, 0x9d, 0x01, 0x2a, w0, w1, h0, h1] = header else {
        return Ok(false);
    };
    let claimed = [[w0, w1], [h0, h1]].map(|side| u32::from(u16::from_le_bytes(side) & 0x3fff));
    Ok(tag & 1 == 0 && claimed != size)
}

fn padded(chunk: &[u8]) -> i64 {
    let size = i64::from(u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]));
    size + size % 2
}

fn u24(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], 0])
}

fn over(source: Rgba<u8>, canvas: Rgba<u8>) -> Rgba<u8> {
    let source_alpha = u32::from(source[3]);
    if source_alpha == 0 {
        return canvas;
    }
    let canvas_alpha = (u32::from(canvas[3]) * (256 - source_alpha)) >> 8;
    let alpha = source_alpha + canvas_alpha;
    let scale = (1 << 24) / alpha;
    let channel = |i: usize| {
        (((u32::from(source[i]) * source_alpha + u32::from(canvas[i]) * canvas_alpha) * scale)
            >> 24) as u8
    };
    Rgba([channel(0), channel(1), channel(2), alpha as u8])
}
