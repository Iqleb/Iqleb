use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter, Cursor, Read, Write};
use std::path::Path;

use image::error::{DecodingError, ImageFormatHint};
use image::{DynamicImage, ImageFormat};

use crate::decode::{color_type_from, HeaderSummary};
use crate::guard::{self, ImageHeader};
use crate::{DecodeFormat, DecodedImage, ImageError};

const MAGIC: &[u8; 4] = b"qoif";
const HEADER_BYTES: usize = 14;
const END_MARKER: [u8; 8] = [0, 0, 0, 0, 0, 0, 0, 1];
const OP_RGB: u8 = 0xfe;
const OP_RGBA: u8 = 0xff;
const MAX_RUN: u32 = 62;
const MEMORY_SOURCE: &str = "<input>";

type Pixel = [u8; 4];

#[derive(Debug, Clone, Copy)]
struct Header {
    width: u32,
    height: u32,
    channels: u8,
}

impl Header {
    fn color(self) -> image::ColorType {
        if self.channels == 3 {
            image::ColorType::Rgb8
        } else {
            image::ColorType::Rgba8
        }
    }
}

fn damaged(message: &str) -> image::ImageError {
    image::ImageError::Decoding(DecodingError::new(
        ImageFormatHint::Exact(ImageFormat::Qoi),
        message.to_string(),
    ))
}

fn read_header(reader: &mut impl Read) -> Result<Header, image::ImageError> {
    let mut head = [0u8; HEADER_BYTES];
    reader.read_exact(&mut head)?;
    if &head[..4] != MAGIC {
        return Err(damaged("missing the qoif signature"));
    }
    let channels = head[12];
    if channels != 3 && channels != 4 {
        return Err(damaged("channel count is neither 3 nor 4"));
    }
    if head[13] > 1 {
        return Err(damaged("colour space is neither sRGB nor linear"));
    }
    Ok(Header {
        width: u32::from_be_bytes([head[4], head[5], head[6], head[7]]),
        height: u32::from_be_bytes([head[8], head[9], head[10], head[11]]),
        channels,
    })
}

fn hash([r, g, b, a]: Pixel) -> usize {
    (usize::from(r) * 3 + usize::from(g) * 5 + usize::from(b) * 7 + usize::from(a) * 11) % 64
}

fn byte(reader: &mut impl BufRead) -> Result<u8, image::ImageError> {
    let mut one = [0u8; 1];
    reader.read_exact(&mut one)?;
    Ok(one[0])
}

fn decode_pixels(
    reader: &mut impl BufRead,
    header: Header,
) -> Result<DynamicImage, image::ImageError> {
    let channels = usize::from(header.channels);
    let mut image = if channels == 3 {
        DynamicImage::new_rgb8(header.width, header.height)
    } else {
        DynamicImage::new_rgba8(header.width, header.height)
    };
    let mut index = [[0u8; 4]; 64];
    let mut pixel: Pixel = [0, 0, 0, 255];
    let mut run = 0u32;
    let samples: &mut [u8] = match &mut image {
        DynamicImage::ImageRgb8(pixels) => pixels,
        DynamicImage::ImageRgba8(pixels) => pixels,
        _ => unreachable!("allocated as 8-bit RGB or RGBA above"),
    };
    for out in samples.chunks_exact_mut(channels) {
        if run > 0 {
            run -= 1;
        } else {
            let tag = byte(reader)?;
            match tag {
                OP_RGB => {
                    for channel in &mut pixel[..3] {
                        *channel = byte(reader)?;
                    }
                }
                OP_RGBA => reader.read_exact(&mut pixel)?,
                _ => match tag >> 6 {
                    0 => pixel = index[usize::from(tag)],
                    1 => {
                        pixel[0] = pixel[0].wrapping_add((tag >> 4 & 3).wrapping_sub(2));
                        pixel[1] = pixel[1].wrapping_add((tag >> 2 & 3).wrapping_sub(2));
                        pixel[2] = pixel[2].wrapping_add((tag & 3).wrapping_sub(2));
                    }
                    2 => {
                        let next = byte(reader)?;
                        let green = (tag & 0x3f).wrapping_sub(32);
                        pixel[0] =
                            pixel[0].wrapping_add(green.wrapping_add(next >> 4).wrapping_sub(8));
                        pixel[1] = pixel[1].wrapping_add(green);
                        pixel[2] =
                            pixel[2].wrapping_add(green.wrapping_add(next & 15).wrapping_sub(8));
                    }
                    _ => run = u32::from(tag & 0x3f),
                },
            }
            index[hash(pixel)] = pixel;
        }
        out.copy_from_slice(&pixel[..channels]);
    }
    Ok(image)
}

fn checked(source: &str, header: Header) -> Result<(), ImageError> {
    guard::check_in_house_decode(
        source,
        "QOI",
        guard::Decoding::Still(Some(ImageFormat::Qoi)),
        header.width,
        header.height,
        header.color().bytes_per_pixel().into(),
    )
}

fn open(path: &Path) -> Result<(BufReader<File>, String), ImageError> {
    let display = path.display().to_string();
    let file = File::open(path).map_err(|source| ImageError::Read {
        path: display.clone(),
        source,
    })?;
    Ok((BufReader::new(file), display))
}

pub(crate) fn decode_path(path: &Path) -> Result<DecodedImage, ImageError> {
    let (mut reader, display) = open(path)?;
    let invalid = |source| crate::invalid_image(&display, DecodeFormat::Qoi, source);
    let header = read_header(&mut reader).map_err(invalid)?;
    checked(&display, header)?;
    let image = decode_pixels(&mut reader, header).map_err(invalid)?;
    Ok(DecodedImage::from_dynamic(image))
}

pub(crate) fn header_path(path: &Path) -> Result<ImageHeader, ImageError> {
    summary_path(path).map(|(header, _)| header)
}

pub(crate) fn summary_path(path: &Path) -> Result<(ImageHeader, HeaderSummary), ImageError> {
    let (mut reader, display) = open(path)?;
    let invalid = |source| crate::invalid_image(&display, DecodeFormat::Qoi, source);
    let header = read_header(&mut reader).map_err(invalid)?;
    checked(&display, header)?;
    Ok(summarised(header))
}

fn summarised(header: Header) -> (ImageHeader, HeaderSummary) {
    (
        ImageHeader {
            width: header.width,
            height: header.height,
            reoriented: false,
        },
        HeaderSummary {
            width: header.width,
            height: header.height,
            color_type: color_type_from(header.color()),
        },
    )
}

fn invalid_data(source: image::ImageError) -> ImageError {
    ImageError::InvalidImageData {
        format: "qoi",
        source,
    }
}

pub(crate) fn decode_memory(bytes: &[u8]) -> Result<DecodedImage, ImageError> {
    let mut reader = Cursor::new(bytes);
    let header = read_header(&mut reader).map_err(invalid_data)?;
    checked(MEMORY_SOURCE, header)?;
    let image = decode_pixels(&mut reader, header).map_err(invalid_data)?;
    Ok(DecodedImage::from_dynamic(image))
}

pub(crate) fn header_memory(bytes: &[u8]) -> Result<ImageHeader, ImageError> {
    let header = read_header(&mut Cursor::new(bytes)).map_err(invalid_data)?;
    checked(MEMORY_SOURCE, header)?;
    Ok(summarised(header).0)
}

pub(crate) fn matches_signature(head: &[u8]) -> bool {
    head.starts_with(MAGIC)
}

pub(crate) fn encode(image: &DynamicImage, writer: &mut impl Write) -> io::Result<()> {
    let (channels, samples) = match image {
        DynamicImage::ImageRgb8(pixels) => (3u8, pixels.as_raw()),
        DynamicImage::ImageRgba8(pixels) => (4u8, pixels.as_raw()),
        _ => unreachable!("QOI output is converted to 8-bit RGB or RGBA first"),
    };
    let mut header = Vec::with_capacity(HEADER_BYTES);
    header.extend_from_slice(MAGIC);
    header.extend_from_slice(&image.width().to_be_bytes());
    header.extend_from_slice(&image.height().to_be_bytes());
    header.extend_from_slice(&[channels, 0]);
    writer.write_all(&header)?;
    let mut out = BufWriter::new(writer);
    let mut index = [[0u8; 4]; 64];
    let mut previous: Pixel = [0, 0, 0, 255];
    let mut run = 0u32;
    let stride = usize::from(channels);
    for samples in samples.chunks_exact(stride) {
        let pixel: Pixel = [
            samples[0],
            samples[1],
            samples[2],
            samples.get(3).copied().unwrap_or(255),
        ];
        if pixel == previous {
            run += 1;
            if run == MAX_RUN {
                out.write_all(&[0xc0 | (run - 1) as u8])?;
                run = 0;
            }
            continue;
        }
        if run > 0 {
            out.write_all(&[0xc0 | (run - 1) as u8])?;
            run = 0;
        }
        let slot = hash(pixel);
        if index[slot] == pixel {
            out.write_all(&[slot as u8])?;
        } else {
            index[slot] = pixel;
            if pixel[3] != previous[3] {
                out.write_all(&[OP_RGBA, pixel[0], pixel[1], pixel[2], pixel[3]])?;
            } else {
                let dr = i32::from(pixel[0].wrapping_sub(previous[0]) as i8);
                let dg = i32::from(pixel[1].wrapping_sub(previous[1]) as i8);
                let db = i32::from(pixel[2].wrapping_sub(previous[2]) as i8);
                let (dr_dg, db_dg) = (dr - dg, db - dg);
                if [dr, dg, db].iter().all(|d| (-2..=1).contains(d)) {
                    out.write_all(&[0x40 | ((dr + 2) << 4 | (dg + 2) << 2 | (db + 2)) as u8])?;
                } else if (-32..=31).contains(&dg)
                    && (-8..=7).contains(&dr_dg)
                    && (-8..=7).contains(&db_dg)
                {
                    out.write_all(&[
                        0x80 | (dg + 32) as u8,
                        ((dr_dg + 8) << 4 | (db_dg + 8)) as u8,
                    ])?;
                } else {
                    out.write_all(&[OP_RGB, pixel[0], pixel[1], pixel[2]])?;
                }
            }
        }
        previous = pixel;
    }
    if run > 0 {
        out.write_all(&[0xc0 | (run - 1) as u8])?;
    }
    out.write_all(&END_MARKER)?;
    out.flush()
}
