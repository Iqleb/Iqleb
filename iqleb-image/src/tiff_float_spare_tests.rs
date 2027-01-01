use crate::{decode_from_path, DecodedImage, ImageError};

fn decode(bytes: &[u8]) -> Result<DecodedImage, ImageError> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("spare.tif");
    std::fs::write(&path, bytes).unwrap();
    decode_from_path(&path)
}

const HALVES: [(u16, f32); 8] = [
    (0x0000, 0.0),
    (0x3C00, 1.0),
    (0x4000, 2.0),
    (0x3800, 0.5),
    (0x3400, 0.25),
    (0xC000, -2.0),
    (0x4200, 3.0),
    (0x3E00, 1.5),
];

#[derive(Clone)]
struct Spec {
    bits: u16,
    samples: u16,
    extras: Vec<u16>,
    compression: u16,
    predictor: u16,
    tile: bool,
    big: bool,
    planar: bool,
    width: u32,
    height: u32,
}

impl Spec {
    fn new(bits: u16, samples: u16, extras: &[u16]) -> Self {
        Self {
            bits,
            samples,
            extras: extras.to_vec(),
            compression: 1,
            predictor: 1,
            tile: false,
            big: false,
            planar: false,
            width: 37,
            height: 21,
        }
    }

    fn spare(bits: u16, samples: u16) -> Self {
        Self::new(bits, samples, &vec![0; usize::from(samples) - 3])
    }

    fn index(&self, x: u32, y: u32, channel: u16) -> usize {
        (x as usize * 7 + y as usize * 3 + usize::from(channel) * 5) % HALVES.len()
    }

    fn value(&self, x: u32, y: u32, channel: u16) -> f32 {
        HALVES[self.index(x, y, channel)].1
    }

    fn element(&self, x: u32, y: u32, channel: u16) -> Vec<u8> {
        let index = self.index(x, y, channel);
        match self.bits {
            16 => HALVES[index].0.to_be_bytes().to_vec(),
            32 => HALVES[index].1.to_bits().to_be_bytes().to_vec(),
            _ => f64::from(HALVES[index].1).to_bits().to_be_bytes().to_vec(),
        }
    }

    fn block(
        &self,
        channels: std::ops::Range<u16>,
        left: u32,
        top: u32,
        width: u32,
        rows: u32,
    ) -> Vec<u8> {
        let size = usize::from(self.bits / 8);
        let samples = channels.len();
        let mut out = Vec::new();
        for y in top..top + rows {
            let mut row = Vec::new();
            for x in left..left + width {
                for channel in channels.clone() {
                    let inside = x < self.width && y < self.height;
                    let mut element = if inside {
                        self.element(x, y, channel)
                    } else {
                        vec![0; size]
                    };
                    if !self.big && self.predictor != 3 {
                        element.reverse();
                    }
                    row.extend(element);
                }
            }
            if self.predictor == 3 {
                let count = row.len() / size;
                let mut planes = vec![0u8; row.len()];
                for element in 0..count {
                    for byte in 0..size {
                        planes[byte * count + element] = row[element * size + byte];
                    }
                }
                for index in (samples..planes.len()).rev() {
                    planes[index] = planes[index].wrapping_sub(planes[index - samples]);
                }
                row = planes;
            }
            out.extend(row);
        }
        out
    }

    fn compressed(&self, raw: Vec<u8>) -> Vec<u8> {
        match self.compression {
            5 => {
                let mut bits = Vec::new();
                for code in raw
                    .iter()
                    .flat_map(|byte| [256, u16::from(*byte)])
                    .chain([257])
                {
                    bits.extend((0..9).rev().map(|shift| (code >> shift) & 1 == 1));
                }
                bits.chunks(8)
                    .map(|chunk| {
                        (0..8).fold(0u8, |byte, bit| {
                            (byte << 1) | u8::from(chunk.get(bit).copied().unwrap_or(false))
                        })
                    })
                    .collect()
            }
            8 => {
                let mut out = vec![0x78, 0x01];
                let blocks: Vec<&[u8]> = raw.chunks(65535).collect();
                for (index, block) in blocks.iter().enumerate() {
                    out.push(u8::from(index + 1 == blocks.len()));
                    out.extend((block.len() as u16).to_le_bytes());
                    out.extend((!(block.len() as u16)).to_le_bytes());
                    out.extend(*block);
                }
                let (mut a, mut b) = (1u32, 0u32);
                for byte in &raw {
                    a = (a + u32::from(*byte)) % 65521;
                    b = (b + a) % 65521;
                }
                out.extend(((b << 16) | a).to_be_bytes());
                out
            }
            _ => raw,
        }
    }

    fn bytes(&self) -> Vec<u8> {
        let mut file = vec![0u8; 8];
        let mut chunks = Vec::new();
        let (across, down, chunk_width, chunk_rows) = if self.tile {
            (self.width.div_ceil(16), self.height.div_ceil(16), 16, 16)
        } else {
            (1, self.height.div_ceil(7), self.width, 7)
        };
        let planes: Vec<_> = if self.planar {
            (0..self.samples).map(|plane| plane..plane + 1).collect()
        } else {
            std::iter::once(0..self.samples).collect()
        };
        for plane in planes {
            for row in 0..down {
                for column in 0..across {
                    let raw = self.block(
                        plane.clone(),
                        column * chunk_width,
                        row * chunk_rows,
                        chunk_width,
                        chunk_rows,
                    );
                    chunks.push((file.len() as u32, self.compressed(raw)));
                    file.extend(&chunks.last().unwrap().1);
                }
            }
        }
        let long = |value: u32| (4u16, 1u32, vec![value as u64]);
        let short = |value: u16| (3u16, 1u32, vec![u64::from(value)]);
        let shorts = |values: Vec<u16>| {
            (
                3u16,
                values.len() as u32,
                values.into_iter().map(u64::from).collect(),
            )
        };
        let longs = |values: Vec<u32>| {
            (
                4u16,
                values.len() as u32,
                values.into_iter().map(u64::from).collect(),
            )
        };
        let mut tags = vec![
            (256u16, long(self.width)),
            (257, long(self.height)),
            (258, shorts(vec![self.bits; usize::from(self.samples)])),
            (259, short(self.compression)),
            (262, short(2)),
            (277, short(self.samples)),
            (284, short(if self.planar { 2 } else { 1 })),
            (339, shorts(vec![3; usize::from(self.samples)])),
        ];
        let offsets = longs(chunks.iter().map(|chunk| chunk.0).collect());
        let counts = longs(chunks.iter().map(|chunk| chunk.1.len() as u32).collect());
        if self.tile {
            tags.extend([
                (322, long(16)),
                (323, long(16)),
                (324, offsets),
                (325, counts),
            ]);
        } else {
            tags.extend([(273, offsets), (278, long(7)), (279, counts)]);
        }
        if self.predictor == 3 {
            tags.push((317, short(3)));
        }
        if !self.extras.is_empty() {
            tags.push((338, shorts(self.extras.clone())));
        }
        tags.sort_by_key(|tag| tag.0);

        let put16 = |out: &mut Vec<u8>, value: u16| {
            out.extend(if self.big {
                value.to_be_bytes()
            } else {
                value.to_le_bytes()
            })
        };
        let put32 = |out: &mut Vec<u8>, value: u32| {
            out.extend(if self.big {
                value.to_be_bytes()
            } else {
                value.to_le_bytes()
            })
        };
        let mut spill = Vec::new();
        let spill_at = file.len() + 2 + tags.len() * 12 + 4;
        let mut ifd = Vec::new();
        put16(&mut ifd, tags.len() as u16);
        for (tag, (kind, count, values)) in &tags {
            put16(&mut ifd, *tag);
            put16(&mut ifd, *kind);
            put32(&mut ifd, *count);
            let width = if *kind == 3 { 2 } else { 4 };
            let mut data = Vec::new();
            for value in values {
                if width == 2 {
                    put16(&mut data, *value as u16);
                } else {
                    put32(&mut data, *value as u32);
                }
            }
            if data.len() <= 4 {
                data.resize(4, 0);
                ifd.extend(data);
            } else {
                put32(&mut ifd, (spill_at + spill.len()) as u32);
                spill.extend(data);
            }
        }
        put32(&mut ifd, 0);
        let ifd_at = file.len() as u32;
        file.extend(ifd);
        file.extend(spill);
        file[..2].copy_from_slice(if self.big { b"MM" } else { b"II" });
        let (magic, pointer) = if self.big {
            (42u16.to_be_bytes(), ifd_at.to_be_bytes())
        } else {
            (42u16.to_le_bytes(), ifd_at.to_le_bytes())
        };
        file[2..4].copy_from_slice(&magic);
        file[4..8].copy_from_slice(&pointer);
        file
    }

    fn stored(&self, channels: u16) -> Vec<f32> {
        (0..self.height)
            .flat_map(|y| (0..self.width).map(move |x| (x, y)))
            .flat_map(|(x, y)| (0..channels).map(move |channel| self.value(x, y, channel)))
            .collect()
    }
}

fn layouts(bits: u16, samples: u16) -> Vec<Spec> {
    let mut specs = Vec::new();
    for compression in [1, 5, 8] {
        for predictor in [1, 3] {
            for tile in [false, true] {
                for big in [false, true] {
                    for (width, height) in [(37, 21), (16, 16), (1, 1)] {
                        let mut spec = Spec::spare(bits, samples);
                        spec.compression = compression;
                        spec.predictor = predictor;
                        spec.tile = tile;
                        spec.big = big;
                        spec.width = width;
                        spec.height = height;
                        specs.push(spec);
                    }
                }
            }
        }
    }
    specs
}

fn assert_colour(spec: &Spec) {
    let image = decode(&spec.bytes())
        .unwrap_or_else(|error| panic!("{}", error))
        .inner()
        .to_rgb32f()
        .into_raw();
    assert!(
        image == spec.stored(3),
        "{} bits {} samples compression {} predictor {} tile {} big {} {}x{}",
        spec.bits,
        spec.samples,
        spec.compression,
        spec.predictor,
        spec.tile,
        spec.big,
        spec.width,
        spec.height
    );
}

#[test]
fn four_five_and_six_sample_float_pages_decode_in_every_layout() {
    for samples in [4, 5, 6] {
        for spec in layouts(32, samples) {
            assert_colour(&spec);
        }
    }
}

#[test]
fn half_and_double_float_pages_with_spare_samples_read_as_32_bit_float() {
    for bits in [16, 64] {
        for samples in [4, 5, 6] {
            for spec in layouts(bits, samples) {
                assert_colour(&spec);
            }
        }
    }
}

#[test]
fn float_pages_without_spare_samples_or_with_declared_alpha_keep_decoding() {
    for bits in [16, 32, 64] {
        for (samples, extras) in [(3, vec![]), (4, vec![2])] {
            for compression in [1, 5, 8] {
                for tile in [false, true] {
                    let mut spec = Spec::new(bits, samples, &extras);
                    spec.compression = compression;
                    spec.tile = tile;
                    let decoded = decode(&spec.bytes()).unwrap();
                    let image = decoded.inner();
                    let expected = spec.stored(samples);
                    let got = if samples == 3 {
                        image.to_rgb32f().into_raw()
                    } else {
                        image.to_rgba32f().into_raw()
                    };
                    assert!(got == expected, "{bits} {samples} {compression} {tile}");
                }
            }
        }
    }
}

#[test]
fn planar_float_pages_with_spare_samples_keep_decoding_to_the_stored_colour() {
    for (compression, predictor) in [(1, 1), (5, 1), (8, 3)] {
        let mut spec = Spec::spare(32, 4);
        spec.planar = true;
        spec.compression = compression;
        spec.predictor = predictor;
        assert_colour(&spec);
    }
}

#[test]
fn a_four_sample_float_page_without_an_extra_samples_tag_keeps_its_fourth_sample() {
    let spec = Spec::new(32, 4, &[]);
    let decoded = decode(&spec.bytes()).unwrap();
    assert_eq!(decoded.inner().to_rgba32f().into_raw(), spec.stored(4));
}

fn assert_alpha_page(spec: &Spec) {
    let straight = |pixel: &[f32]| {
        let alpha = pixel[3];
        let colour = |value: f32| match spec.extras[0] {
            1 if alpha > 0. => value / alpha,
            1 => 0.,
            _ => value,
        };
        [colour(pixel[0]), colour(pixel[1]), colour(pixel[2]), alpha]
    };
    let expected: Vec<f32> = spec.stored(4).chunks(4).flat_map(straight).collect();
    let decoded = decode(&spec.bytes()).unwrap_or_else(|error| panic!("{error}"));
    let image::DynamicImage::ImageRgba32F(image) = decoded.inner() else {
        panic!("not RGBA");
    };
    assert!(
        *image.as_raw() == expected,
        "{} bits extras {:?} predictor {} tile {}",
        spec.bits,
        spec.extras,
        spec.predictor,
        spec.tile
    );
}

fn alpha_layouts(extras: &[u16]) -> Vec<Spec> {
    let mut specs = Vec::new();
    for bits in [16, 32, 64] {
        for predictor in [1, 3] {
            for tile in [false, true] {
                let mut spec = Spec::new(bits, 3 + extras.len() as u16, extras);
                spec.predictor = predictor;
                spec.compression = if predictor == 3 { 8 } else { 1 };
                spec.tile = tile;
                specs.push(spec);
            }
        }
    }
    specs
}

#[test]
fn float_pages_with_alpha_before_other_extra_samples_keep_the_alpha() {
    for extras in [&[2, 0][..], &[1, 0], &[2, 2], &[2, 1], &[1, 0, 0]] {
        for spec in alpha_layouts(extras) {
            assert_alpha_page(&spec);
        }
    }
}

#[test]
fn float_pages_whose_first_extra_sample_is_spare_read_as_rgb() {
    for extras in [&[0, 2][..], &[0, 1]] {
        for spec in alpha_layouts(extras) {
            assert_colour(&spec);
            let decoded = decode(&spec.bytes()).unwrap();
            assert!(!decoded.inner().color().has_alpha());
        }
    }
}
