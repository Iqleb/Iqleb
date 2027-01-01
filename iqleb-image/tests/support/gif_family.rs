use image::{DynamicImage, ImageBuffer};

pub struct Lcg(pub u64);

impl Lcg {
    pub fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }
}

pub fn fingerprint(bytes: &[u8]) -> (usize, u64) {
    let hash = bytes.iter().fold(0xCBF2_9CE4_8422_2325u64, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01B3)
    });
    (bytes.len(), hash)
}

const SIZES: [(u32, u32); 3] = [(7, 5), (33, 31), (130, 70)];

const BITS: [u32; 3] = [1, 3, 8];

const SEEDS: [u64; 2] = [11, 12];

fn sample(lcg: &mut Lcg, bits: u32) -> u8 {
    let level = lcg.next() as u32 & ((1 << bits) - 1);
    (level * 255 / ((1 << bits) - 1)) as u8
}

fn alpha(lcg: &mut Lcg, kind: usize, index: u32) -> u8 {
    match (kind % 3, index % 7) {
        (0, _) => 255,
        (1, 0) => 0,
        (1, _) => 255,
        (_, 0) => 0,
        (_, 1) => lcg.next() as u8 | 1,
        _ => 255,
    }
}

fn image(kind: usize, width: u32, height: u32, bits: u32, seed: u64) -> DynamicImage {
    let mut lcg = Lcg(seed);
    let mut index = 0;
    let mut pixel = |lcg: &mut Lcg| {
        index += 1;
        let a = alpha(lcg, kind, index);
        ([sample(lcg, bits), sample(lcg, bits), sample(lcg, bits)], a)
    };
    match kind {
        0..=2 => DynamicImage::ImageRgb8(ImageBuffer::from_fn(width, height, |_, _| {
            image::Rgb(pixel(&mut lcg).0)
        })),
        3..=5 => DynamicImage::ImageRgba8(ImageBuffer::from_fn(width, height, |_, _| {
            let ([r, g, b], a) = pixel(&mut lcg);
            image::Rgba([r, g, b, a])
        })),
        6..=8 => DynamicImage::ImageLuma8(ImageBuffer::from_fn(width, height, |_, _| {
            image::Luma([pixel(&mut lcg).0[0]])
        })),
        9..=11 => DynamicImage::ImageLumaA8(ImageBuffer::from_fn(width, height, |_, _| {
            let ([l, ..], a) = pixel(&mut lcg);
            image::LumaA([l, a])
        })),
        _ => DynamicImage::ImageRgba16(ImageBuffer::from_fn(width, height, |_, _| {
            let ([r, g, b], a) = pixel(&mut lcg);
            image::Rgba([
                u16::from(r) << 8 | u16::from(g),
                u16::from(g) << 8 | u16::from(b),
                u16::from(b) << 8 | u16::from(r),
                u16::from(a) << 8 | u16::from(a),
            ])
        })),
    }
}

pub fn family() -> Vec<DynamicImage> {
    let mut images = Vec::new();
    for kind in 0..15 {
        for (width, height) in SIZES {
            for bits in BITS {
                for seed in SEEDS {
                    images.push(image(kind, width, height, bits, seed));
                }
            }
        }
    }
    images
}

pub const EXPECTED: (usize, u64) = (4320, 1498968983875035413);
