#![allow(dead_code)]

use image::{DynamicImage, ImageBuffer};
use iqleb_image::{encode_to_memory, DecodedImage, EncodeFormat, ImageOptions};

pub type Rgba = [u8; 4];

pub fn pixels(width: u32, height: u32, f: impl Fn(u32, u32) -> Rgba) -> Vec<Rgba> {
    (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|(x, y)| f(x, y))
        .collect()
}

pub fn gradient(width: u32, height: u32) -> Vec<Rgba> {
    pixels(width, height, |x, y| {
        [
            (x * 255 / width.max(1)) as u8,
            (y * 255 / height.max(1)) as u8,
            ((x + y) * 7 % 256) as u8,
            255 - ((x * 3 + y) % 200) as u8,
        ]
    })
}

pub fn flat(samples: &[Rgba]) -> Vec<u8> {
    samples.iter().flatten().copied().collect()
}

pub fn rgba_image(width: u32, height: u32, samples: &[Rgba]) -> DecodedImage {
    DecodedImage::from_dynamic(DynamicImage::ImageRgba8(
        ImageBuffer::from_raw(width, height, flat(samples)).unwrap(),
    ))
}

pub fn png(width: u32, height: u32, samples: &[Rgba]) -> Vec<u8> {
    encode_to_memory(
        EncodeFormat::Png,
        &rgba_image(width, height, samples),
        ImageOptions::default(),
    )
    .unwrap()
}

pub fn ico(entries: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = vec![0, 0, 1, 0];
    bytes.extend((entries.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * entries.len();
    for entry in entries {
        bytes.extend([0; 4]);
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(32u16.to_le_bytes());
        bytes.extend((entry.len() as u32).to_le_bytes());
        bytes.extend((offset as u32).to_le_bytes());
        offset += entry.len();
    }
    entries.iter().for_each(|entry| bytes.extend(entry));
    bytes
}

pub fn icns(chunks: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let total = 8 + chunks.iter().map(|(_, data)| 8 + data.len()).sum::<usize>();
    let mut bytes = b"icns".to_vec();
    bytes.extend((total as u32).to_be_bytes());
    for (tag, data) in chunks {
        bytes.extend(*tag);
        bytes.extend((8 + data.len() as u32).to_be_bytes());
        bytes.extend(data);
    }
    bytes
}

fn dib_header(width: u32, height: u32, bits: u16, colours: u32) -> Vec<u8> {
    let mut head = 40u32.to_le_bytes().to_vec();
    head.extend(width.to_le_bytes());
    head.extend((height * 2).to_le_bytes());
    head.extend(1u16.to_le_bytes());
    head.extend(bits.to_le_bytes());
    head.extend([0; 16]);
    head.extend(colours.to_le_bytes());
    head.extend([0; 4]);
    head
}

fn rows(width: u32, height: u32, bits: u32, row: impl Fn(u32) -> Vec<u8>) -> Vec<u8> {
    let stride = (width * bits).div_ceil(32) as usize * 4;
    (0..height)
        .rev()
        .flat_map(|y| {
            let mut line = row(y);
            line.resize(stride, 0);
            line
        })
        .collect()
}

pub fn mask_rows(width: u32, height: u32, hidden: impl Fn(u32, u32) -> bool) -> Vec<u8> {
    rows(width, height, 1, |y| {
        let mut line = vec![0u8; width.div_ceil(8) as usize];
        for x in (0..width).filter(|&x| hidden(x, y)) {
            line[x as usize / 8] |= 0x80 >> (x % 8);
        }
        line
    })
}

pub fn dib32(width: u32, height: u32, samples: &[Rgba], mask: Option<Vec<u8>>) -> Vec<u8> {
    let mut bytes = dib_header(width, height, 32, 0);
    bytes.extend(rows(width, height, 32, |y| {
        (0..width)
            .flat_map(|x| {
                let [r, g, b, a] = samples[(y * width + x) as usize];
                [b, g, r, a]
            })
            .collect()
    }));
    bytes.extend(mask.unwrap_or_else(|| mask_rows(width, height, |_, _| false)));
    bytes
}

pub fn dib24(width: u32, height: u32, samples: &[Rgba], mask: Vec<u8>) -> Vec<u8> {
    let mut bytes = dib_header(width, height, 24, 0);
    bytes.extend(rows(width, height, 24, |y| {
        (0..width)
            .flat_map(|x| {
                let [r, g, b, _] = samples[(y * width + x) as usize];
                [b, g, r]
            })
            .collect()
    }));
    bytes.extend(mask);
    bytes
}

pub fn dib8(
    width: u32,
    height: u32,
    palette: &[[u8; 3]],
    index: impl Fn(u32, u32) -> u8,
) -> Vec<u8> {
    let mut bytes = dib_header(width, height, 8, palette.len() as u32);
    bytes.extend(palette.iter().flat_map(|[r, g, b]| [*b, *g, *r, 0]));
    bytes.extend(rows(width, height, 8, |y| {
        (0..width).map(|x| index(x, y)).collect()
    }));
    bytes.extend(mask_rows(width, height, |_, _| false));
    bytes
}

pub fn dib1(width: u32, height: u32, bright: impl Fn(u32, u32) -> bool) -> Vec<u8> {
    let mut bytes = dib_header(width, height, 1, 2);
    bytes.extend([0, 0, 0, 0, 255, 255, 255, 0]);
    bytes.extend(mask_rows(width, height, &bright));
    bytes.extend(mask_rows(width, height, |_, _| false));
    bytes
}

pub fn rle(plane: &[u8]) -> Vec<u8> {
    let mut packed = Vec::new();
    let mut at = 0;
    while at < plane.len() {
        let run = plane[at..]
            .iter()
            .take(130)
            .take_while(|&&byte| byte == plane[at])
            .count();
        if run >= 3 {
            packed.extend([0x80 + (run - 3) as u8, plane[at]]);
            at += run;
        } else {
            let literal = plane[at..]
                .iter()
                .enumerate()
                .take(128)
                .take_while(|&(i, &byte)| {
                    i < 2
                        || !(plane.get(at + i + 1) == Some(&byte)
                            && plane.get(at + i + 2) == Some(&byte))
                })
                .count()
                .max(1);
            packed.push((literal - 1) as u8);
            packed.extend(&plane[at..at + literal]);
            at += literal;
        }
    }
    packed
}

pub fn legacy_planes(samples: &[Rgba], leading: &[u8]) -> Vec<u8> {
    let mut data = leading.to_vec();
    for channel in 0..3 {
        let plane: Vec<u8> = samples.iter().map(|pixel| pixel[channel]).collect();
        data.extend(rle(&plane));
    }
    data
}

pub fn alpha_plane(samples: &[Rgba]) -> Vec<u8> {
    samples.iter().map(|pixel| pixel[3]).collect()
}
