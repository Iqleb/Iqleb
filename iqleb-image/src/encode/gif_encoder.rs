use std::borrow::Cow;
use std::collections::HashMap;
use std::io::{self, BufWriter, Cursor, Seek, Write};

use image::{DynamicImage, Rgba};

use super::{encodable, jpeg_encoder::over_white};
use crate::{DecodedImage, EncodeFormat, ImageError};
pub(super) fn encode_gif<W: Write + Seek>(
    image: &DecodedImage,
    w: &mut W,
) -> Result<(), ImageError> {
    let mut sink = TablelessHeader::new(BufWriter::new(w));
    let written = match gif_frame(encodable(EncodeFormat::Gif, image.inner())) {
        Ok(frame) => write_gif_frame(&frame, &mut sink).map_err(|source| match source {
            gif::EncodingError::Io(source) => image::ImageError::IoError(source),
            source => image::ImageError::Encoding(image::error::EncodingError::new(
                image::ImageFormat::Gif.into(),
                source,
            )),
        }),
        Err(oversized) => {
            let mut buffer = Cursor::new(Vec::new());
            oversized
                .write_to(&mut buffer, image::ImageFormat::Gif)
                .and_then(|()| {
                    sink.write_all(buffer.get_ref())
                        .map_err(image::ImageError::IoError)
                })
        }
    };
    written
        .and_then(|()| sink.flush().map_err(image::ImageError::IoError))
        .map_err(|source| ImageError::EncodeFailed {
            format: EncodeFormat::Gif.label(),
            source,
        })
}

struct TablelessHeader<W: Write> {
    out: W,
    head: Vec<u8>,
    passed: bool,
}

impl<W: Write> TablelessHeader<W> {
    fn new(out: W) -> Self {
        Self {
            out,
            head: Vec::new(),
            passed: false,
        }
    }
}

impl<W: Write> Write for TablelessHeader<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.passed {
            return self.out.write(buf);
        }
        self.head.extend_from_slice(buf);
        if self.head.len() > 10 {
            let flags = self.head[10];
            let table = if flags & 0x80 != 0 {
                3 << ((flags & 7) + 1)
            } else {
                0
            };
            if self.head.len() >= 13 + table {
                if table > 0 {
                    self.head.drain(13..13 + table);
                    self.head[10] = 0;
                }
                self.passed = true;
                self.out.write_all(&std::mem::take(&mut self.head))?;
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}

const GIF_TRANSPARENT_INDEX: u8 = u8::MAX;

const GIF_PALETTE_SIZE: usize = GIF_TRANSPARENT_INDEX as usize + 1;

const BUCKET_BITS: usize = 5;

const BUCKETS: usize = 1 << (3 * BUCKET_BITS);

const MAX_POINTS: usize = GIF_PALETTE_SIZE << (3 * (8 - BUCKET_BITS));

fn gif_frame(image: Cow<'_, DynamicImage>) -> Result<gif::Frame<'static>, Cow<'_, DynamicImage>> {
    let (Ok(width), Ok(height)) = (u16::try_from(image.width()), u16::try_from(image.height()))
    else {
        return Err(image);
    };
    let rgba = match image {
        Cow::Borrowed(borrowed) => borrowed.to_rgba8(),
        Cow::Owned(owned) => owned.into_rgba8(),
    };
    let mut frame = gif_rgba_frame(width, height, rgba);
    frame.dispose = gif::DisposalMethod::Background;
    Ok(frame)
}

fn gif_rgba_frame(width: u16, height: u16, mut rgba: image::RgbaImage) -> gif::Frame<'static> {
    let transparent = rgba.pixels().any(|Rgba([_, _, _, a])| *a == 0);
    let colours = GIF_PALETTE_SIZE - usize::from(transparent);
    if exceeds_palette(&rgba, colours) {
        return quantised_frame(width, height, &rgba, colours);
    }
    gif::Frame::from_rgba_speed(width, height, &mut rgba, 1)
}

fn exceeds_palette(rgba: &image::RgbaImage, colours: usize) -> bool {
    let mut table = [0u32; 1024];
    let mut seen = 0;
    for Rgba([r, g, b, _]) in rgba.pixels().filter(|Rgba([_, _, _, a])| *a != 0) {
        let key = 1 << 24 | u32::from(*r) << 16 | u32::from(*g) << 8 | u32::from(*b);
        let mut slot = (key.wrapping_mul(0x9E37_79B1) >> 22) as usize;
        while table[slot] != 0 && table[slot] != key {
            slot = (slot + 1) % table.len();
        }
        if table[slot] == 0 {
            table[slot] = key;
            seen += 1;
            if seen > colours {
                return true;
            }
        }
    }
    false
}

fn rgb(Rgba([r, g, b, _]): &Rgba<u8>) -> [u8; 3] {
    [*r, *g, *b]
}

fn bucket(rgb: [u8; 3]) -> usize {
    rgb.iter().fold(0, |bucket, &channel| {
        bucket << BUCKET_BITS | usize::from(channel >> (8 - BUCKET_BITS))
    })
}

fn bucket_level(bucket: usize, channel: usize) -> usize {
    (bucket >> (BUCKET_BITS * (2 - channel))) & ((1 << BUCKET_BITS) - 1)
}

fn median_cut(
    points: &[[u8; 3]],
    weights: &[u64],
    seed: impl Fn(usize) -> usize,
    colours: usize,
) -> Vec<u8> {
    let mut order: Vec<usize> = (0..points.len()).collect();
    order.sort_unstable_by_key(|&p| (seed(p), p));
    let mut boxes = Vec::new();
    let mut start = 0;
    for run in order.chunk_by(|&a, &b| seed(a) == seed(b)) {
        boxes.push(start..start + run.len());
        start += run.len();
    }
    while boxes.len() < colours {
        let Some(largest) = (0..boxes.len())
            .filter(|&i| boxes[i].len() > 1)
            .max_by_key(|&i| {
                order[boxes[i].clone()]
                    .iter()
                    .map(|&p| weights[p])
                    .sum::<u64>()
            })
        else {
            break;
        };
        let range = boxes.swap_remove(largest);
        let members = &mut order[range.clone()];
        let spread = |c: usize| {
            let levels = members.iter().map(|&p| points[p][c]);
            levels.clone().max().unwrap_or(0) - levels.min().unwrap_or(0)
        };
        let widest = (0..3).max_by_key(|&c| spread(c)).unwrap_or(0);
        members.sort_unstable_by_key(|&p| (points[p][widest], p));
        let total: u64 = members.iter().map(|&p| weights[p]).sum();
        let mut below = 0;
        let split = members
            .iter()
            .position(|&p| {
                below += weights[p];
                below * 2 >= total
            })
            .map_or(1, |i| i + 1)
            .min(members.len() - 1);
        boxes.push(range.start..range.start + split);
        boxes.push(range.start + split..range.end);
    }
    let mut assigned = vec![0u8; points.len().min(MAX_POINTS)];
    for (index, range) in boxes.iter().enumerate() {
        for &p in &order[range.clone()] {
            assigned[p] = index as u8;
        }
    }
    assigned
}

fn quantised_frame(
    width: u16,
    height: u16,
    rgba: &image::RgbaImage,
    colours: usize,
) -> gif::Frame<'static> {
    let mut counts = vec![0u32; BUCKETS];
    for pixel in rgba.pixels().filter(|Rgba([_, _, _, a])| *a != 0) {
        counts[bucket(rgb(pixel))] += 1;
    }
    let used: Vec<usize> = (0..BUCKETS).filter(|&b| counts[b] > 0).collect();
    if used.len() < colours {
        return exact_quantised_frame(width, height, rgba, colours);
    }
    let points: Vec<[u8; 3]> = used
        .iter()
        .map(|&b| [0, 1, 2].map(|c| bucket_level(b, c) as u8))
        .collect();
    let weights: Vec<u64> = used.iter().map(|&b| u64::from(counts[b])).collect();
    let mut index_of = vec![0u8; BUCKETS];
    for (&b, index) in used
        .iter()
        .zip(median_cut(&points, &weights, |_| 0, colours))
    {
        index_of[b] = index;
    }
    indexed_frame(width, height, rgba, colours, |pixel| {
        index_of[bucket(rgb(pixel))]
    })
}

fn exact_quantised_frame(
    width: u16,
    height: u16,
    rgba: &image::RgbaImage,
    colours: usize,
) -> gif::Frame<'static> {
    let mut counts = HashMap::new();
    for pixel in rgba.pixels().filter(|Rgba([_, _, _, a])| *a != 0) {
        *counts.entry(rgb(pixel)).or_insert(0u64) += 1;
    }
    let mut points: Vec<[u8; 3]> = counts.keys().copied().collect();
    points.sort_unstable();
    let weights: Vec<u64> = points.iter().map(|point| counts[point]).collect();
    let index_of: HashMap<[u8; 3], u8> = points
        .iter()
        .copied()
        .zip(median_cut(
            &points,
            &weights,
            |p| bucket(points[p]),
            colours,
        ))
        .collect();
    indexed_frame(width, height, rgba, colours, |pixel| index_of[&rgb(pixel)])
}

fn indexed_frame(
    width: u16,
    height: u16,
    rgba: &image::RgbaImage,
    colours: usize,
    index_of: impl Fn(&Rgba<u8>) -> u8,
) -> gif::Frame<'static> {
    let mut sums = vec![[0u64; 4]; GIF_PALETTE_SIZE];
    let buffer: Vec<u8> = rgba
        .pixels()
        .map(|pixel| {
            if pixel.0[3] == 0 {
                return GIF_TRANSPARENT_INDEX;
            }
            let index = index_of(pixel);
            let sum = &mut sums[usize::from(index)];
            sum[3] += 1;
            for (total, &value) in sum.iter_mut().zip(&pixel.0[..3]) {
                *total += u64::from(value);
            }
            index
        })
        .collect();
    let palette = sums
        .iter()
        .flat_map(|sum| (0..3).map(move |c| ((sum[c] * 2 + sum[3]) / (sum[3] * 2).max(1)) as u8))
        .collect();
    gif::Frame {
        width,
        height,
        buffer: Cow::Owned(buffer),
        palette: Some(palette),
        transparent: (colours < GIF_PALETTE_SIZE).then_some(GIF_TRANSPARENT_INDEX),
        ..gif::Frame::default()
    }
}

fn write_gif_frame<W: Write>(frame: &gif::Frame<'_>, w: W) -> Result<(), gif::EncodingError> {
    gif::Encoder::new(w, frame.width, frame.height, &[])?.write_frame(frame)
}

pub(super) fn blend_partial_alpha(mut image: image::RgbaImage) -> image::RgbaImage {
    for Rgba([r, g, b, a]) in image.pixels_mut() {
        if (1..u8::MAX).contains(a) {
            for channel in [r, g, b] {
                *channel = over_white(*channel, *a);
            }
            *a = u8::MAX;
        }
    }
    image
}
