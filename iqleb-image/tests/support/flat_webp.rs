#![allow(dead_code)]

struct Bits {
    bytes: Vec<u8>,
    pending: u64,
    count: u32,
}

impl Bits {
    fn put(&mut self, value: u64, width: u32) {
        self.pending |= value << self.count;
        self.count += width;
        while self.count >= 8 {
            self.bytes.push(self.pending as u8);
            self.pending >>= 8;
            self.count -= 8;
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.count > 0 {
            self.bytes.push(self.pending as u8);
        }
        self.bytes
    }
}

pub fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut chunk = [name.as_slice(), &(data.len() as u32).to_le_bytes(), data].concat();
    if data.len() % 2 == 1 {
        chunk.push(0);
    }
    chunk
}

pub fn riff(body: &[u8]) -> Vec<u8> {
    [
        b"RIFF".as_slice(),
        &(body.len() as u32 + 4).to_le_bytes(),
        b"WEBP",
        body,
    ]
    .concat()
}

pub fn flat_lossless(width: u32, height: u32, [r, g, b, a]: [u8; 4]) -> Vec<u8> {
    let mut bits = Bits {
        bytes: Vec::new(),
        pending: 0,
        count: 0,
    };
    bits.put(0x2f, 8);
    bits.put(u64::from(width - 1), 14);
    bits.put(u64::from(height - 1), 14);
    bits.put(u64::from(a != 255), 1);
    bits.put(0, 3);
    bits.put(0, 3);
    for symbol in [g, r, b, a, 0] {
        bits.put(0b01, 2);
        if symbol < 2 {
            bits.put(0, 1);
            bits.put(u64::from(symbol), 1);
        } else {
            bits.put(1, 1);
            bits.put(u64::from(symbol), 8);
        }
    }
    chunk(b"VP8L", &bits.finish())
}

pub fn lossy_with_alpha_placeholder() -> Vec<u8> {
    [chunk(b"ALPH", &[0]), chunk(b"VP8 ", &[0; 4])].concat()
}

pub fn undecodable_lossless() -> Vec<u8> {
    chunk(b"VP8L", &[0x2f])
}

pub fn frame(x: u32, y: u32, width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
    let u24 = |value: u32| value.to_le_bytes()[..3].to_vec();
    let header = [
        u24(x / 2),
        u24(y / 2),
        u24(width - 1),
        u24(height - 1),
        u24(100),
        vec![0],
    ]
    .concat();
    chunk(b"ANMF", &[header.as_slice(), pixels].concat())
}

pub fn animation(width: u32, height: u32, frames: &[Vec<u8>]) -> Vec<u8> {
    let u24 = |value: u32| value.to_le_bytes()[..3].to_vec();
    let mut body = chunk(
        b"VP8X",
        &[vec![0x12, 0, 0, 0], u24(width - 1), u24(height - 1)].concat(),
    );
    body.extend(chunk(b"ANIM", &[0; 6]));
    body.extend(frames.concat());
    riff(&body)
}

pub fn flat_animation(width: u32, height: u32, colours: &[[u8; 4]]) -> Vec<u8> {
    animation(
        width,
        height,
        &colours
            .iter()
            .map(|&colour| frame(0, 0, width, height, &flat_lossless(width, height, colour)))
            .collect::<Vec<_>>(),
    )
}

pub fn still(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
    let u24 = |value: u32| value.to_le_bytes()[..3].to_vec();
    let body = [
        chunk(
            b"VP8X",
            &[vec![0x10, 0, 0, 0], u24(width - 1), u24(height - 1)].concat(),
        ),
        pixels.to_vec(),
    ]
    .concat();
    riff(&body)
}
