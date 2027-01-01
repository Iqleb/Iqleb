pub struct Spec {
    pub precision: u8,
    pub predictor: u8,
    pub shift: u8,
    pub restart: usize,
}

impl Spec {
    pub fn new(precision: u8, predictor: u8) -> Self {
        Self {
            precision,
            predictor,
            shift: 0,
            restart: 0,
        }
    }
}

struct Writer {
    bytes: Vec<u8>,
    held: u32,
    count: u32,
}

impl Writer {
    fn put(&mut self, code: u32, length: u32) {
        for bit in (0..length).rev() {
            self.held = self.held << 1 | (code >> bit) & 1;
            self.count += 1;
            if self.count == 8 {
                self.flush_byte();
            }
        }
    }

    fn flush_byte(&mut self) {
        let byte = self.held as u8;
        self.bytes.push(byte);
        if byte == 0xff {
            self.bytes.push(0);
        }
        self.held = 0;
        self.count = 0;
    }

    fn pad(&mut self) {
        while self.count != 0 {
            self.put(1, 1);
        }
    }
}

fn prediction(predictor: u8, left: i32, above: i32, corner: i32) -> i32 {
    match predictor {
        1 => left,
        2 => above,
        3 => corner,
        4 => left + above - corner,
        5 => left + ((above - corner) >> 1),
        6 => above + ((left - corner) >> 1),
        _ => (left + above) / 2,
    }
}

pub fn table() -> Vec<u8> {
    let mut segment = vec![0xff, 0xc4, 0, 2 + 1 + 16 + 17, 0];
    let mut counts = [0u8; 16];
    counts[4] = 17;
    segment.extend(counts);
    segment.extend(0..17u8);
    segment
}

pub fn headers(spec: &Spec, width: usize, height: usize, components: usize) -> Vec<u8> {
    let mut out = vec![0xff, 0xd8];
    out.extend(table());
    out.extend([0xff, 0xc3]);
    out.extend((8 + 3 * components as u16).to_be_bytes());
    out.push(spec.precision);
    out.extend((height as u16).to_be_bytes());
    out.extend((width as u16).to_be_bytes());
    out.push(components as u8);
    for id in 0..components as u8 {
        out.extend([id + 1, 0x11, 0]);
    }
    if spec.restart > 0 {
        out.extend([0xff, 0xdd, 0, 4]);
        out.extend((spec.restart as u16).to_be_bytes());
    }
    out.extend([0xff, 0xda]);
    out.extend((6 + 2 * components as u16).to_be_bytes());
    out.push(components as u8);
    for id in 0..components as u8 {
        out.extend([id + 1, 0]);
    }
    out.extend([spec.predictor, 0, spec.shift]);
    out
}

pub fn entropy(
    spec: &Spec,
    width: usize,
    height: usize,
    components: usize,
    samples: &[u16],
) -> Vec<u8> {
    assert_eq!(samples.len(), width * height * components);
    let source = |index: usize| i32::from(samples[index] >> spec.shift);
    let mut writer = Writer {
        bytes: Vec::new(),
        held: 0,
        count: 0,
    };
    let mut start = 0;
    let mut restarts = 0;
    for pixel in 0..width * height {
        let (x, y) = (pixel % width, pixel / width);
        if spec.restart > 0 && pixel > 0 && pixel % spec.restart == 0 {
            writer.pad();
            writer.bytes.extend([0xff, 0xd0 + (restarts % 8) as u8]);
            restarts += 1;
            start = pixel;
        }
        for component in 0..components {
            let at = |dx: usize, dy: usize| ((y - dy) * width + x - dx) * components + component;
            let predicted = if pixel == start {
                1 << (spec.precision - spec.shift - 1)
            } else if y == start / width {
                source(at(1, 0))
            } else if x == 0 {
                source(at(0, 1))
            } else {
                prediction(
                    spec.predictor,
                    source(at(1, 0)),
                    source(at(0, 1)),
                    source(at(1, 1)),
                )
            };
            let difference = ((source(pixel * components + component) - predicted) & 0xffff) as u16
                as i16 as i32;
            let category = if difference == 0 {
                0
            } else {
                32 - difference.unsigned_abs().leading_zeros()
            };
            writer.put(category, 5);
            match category {
                0 | 16 => {}
                _ if difference > 0 => writer.put(difference as u32, category),
                _ => writer.put((difference - 1) as u32 & ((1 << category) - 1), category),
            }
        }
    }
    writer.pad();
    writer.bytes
}

pub fn encode(
    spec: &Spec,
    width: usize,
    height: usize,
    components: usize,
    samples: &[u16],
) -> Vec<u8> {
    let mut out = headers(spec, width, height, components);
    out.extend(entropy(spec, width, height, components, samples));
    out.extend([0xff, 0xd9]);
    out
}

pub fn expected(spec: &Spec, samples: &[u16]) -> Vec<u16> {
    samples
        .iter()
        .map(|sample| (sample >> spec.shift) << spec.shift)
        .collect()
}

pub fn pattern(count: usize, precision: u8) -> Vec<u16> {
    let top = (1u32 << precision) - 1;
    (0..count as u32)
        .map(|i| {
            let noise = i.wrapping_mul(2_654_435_761) >> 27;
            ((i * 7 + noise * 3) % (top + 1)) as u16
        })
        .collect()
}

pub fn chunked_tiff(
    (width, height): (usize, usize),
    tile: Option<usize>,
    rows_per_strip: usize,
    (bits, samples, photometric): (u16, usize, u16),
    chunks: &[Vec<u8>],
) -> Vec<u8> {
    let long = |value: usize| u32::try_from(value).unwrap().to_le_bytes();
    let (offsets_tag, counts_tag) = if tile.is_some() {
        (324, 325)
    } else {
        (273, 279)
    };
    let mut entries: Vec<(u16, u16, usize, [u8; 4])> = vec![
        (256, 4, 1, long(width)),
        (257, 4, 1, long(height)),
        (259, 3, 1, [7, 0, 0, 0]),
        (262, 3, 1, [photometric as u8, 0, 0, 0]),
        (277, 3, 1, [samples as u8, 0, 0, 0]),
    ];
    match tile {
        Some(side) => {
            entries.push((322, 4, 1, long(side)));
            entries.push((323, 4, 1, long(side)));
        }
        None => entries.push((278, 4, 1, long(rows_per_strip))),
    }
    let table = 8 + 2 + (entries.len() + 3) * 12 + 4;
    let bits_at = table;
    let offsets_at = bits_at + 6;
    let counts_at = offsets_at + 4 * chunks.len();
    let mut at = counts_at + 4 * chunks.len();
    let mut offsets = Vec::new();
    for chunk in chunks {
        offsets.extend_from_slice(&long(at));
        at += chunk.len();
    }
    let counts: Vec<u8> = chunks.iter().flat_map(|chunk| long(chunk.len())).collect();
    let bits_value = if samples == 1 {
        [bits as u8, (bits >> 8) as u8, 0, 0]
    } else {
        long(bits_at)
    };
    entries.push((258, 3, samples, bits_value));
    entries.push((offsets_tag, 4, chunks.len(), long(offsets_at)));
    entries.push((counts_tag, 4, chunks.len(), long(counts_at)));
    entries.sort_by_key(|entry| entry.0);
    let mut out = b"II\x2a\0\x08\0\0\0".to_vec();
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for (tag, kind, count, value) in entries {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&kind.to_le_bytes());
        out.extend_from_slice(&long(count));
        out.extend_from_slice(&value);
    }
    out.extend_from_slice(&[0; 4]);
    let each = bits.to_le_bytes();
    out.extend_from_slice(&[each[0], each[1], each[0], each[1], each[0], each[1]]);
    out.extend_from_slice(&offsets);
    out.extend_from_slice(&counts);
    out.extend(chunks.concat());
    out
}
