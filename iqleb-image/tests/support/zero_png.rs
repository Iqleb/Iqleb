fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    !crc
}

#[allow(dead_code)]
pub fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let summed = [kind.as_slice(), data].concat();
    [
        (data.len() as u32).to_be_bytes().as_slice(),
        &summed,
        &crc32(&summed).to_be_bytes(),
    ]
    .concat()
}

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
}

#[allow(dead_code)]
pub fn zero_zlib(length: u64) -> Vec<u8> {
    let mut bits = Bits {
        bytes: vec![0x78, 0x01],
        pending: 0,
        count: 0,
    };
    bits.put(0b011, 3);
    bits.put(0x0C, 8);
    for _ in 0..(length - 1) / 258 {
        bits.put(0xA3, 13);
    }
    for _ in 0..(length - 1) % 258 {
        bits.put(0x0C, 8);
    }
    bits.put(0, 7);
    bits.put(0, 7);
    let mut stream = bits.bytes;
    let adler = ((length % 65_521) as u32) << 16 | 1;
    stream.extend(adler.to_be_bytes());
    stream
}

pub fn zero_png(width: u32, height: u32, depth: u8, colour_type: u8) -> Vec<u8> {
    let channels = match colour_type {
        0 => 1,
        4 => 2,
        2 => 3,
        _ => 4,
    };
    let row = 1 + u64::from(width) * channels * u64::from(depth) / 8;
    [
        b"\x89PNG\r\n\x1a\n".to_vec(),
        chunk(
            b"IHDR",
            &[
                width.to_be_bytes().as_slice(),
                &height.to_be_bytes(),
                &[depth, colour_type, 0, 0, 0],
            ]
            .concat(),
        ),
        chunk(b"IDAT", &zero_zlib(row * u64::from(height))),
        chunk(b"IEND", &[]),
    ]
    .concat()
}

#[allow(dead_code)]
pub fn zero_apng(width: u32, height: u32, frames: u32) -> Vec<u8> {
    let control = |sequence: u32, x: u32, size: [u32; 2]| {
        chunk(
            b"fcTL",
            &[
                sequence.to_be_bytes().as_slice(),
                &size[0].to_be_bytes(),
                &size[1].to_be_bytes(),
                &x.to_be_bytes(),
                &0u32.to_be_bytes(),
                &1u16.to_be_bytes(),
                &10u16.to_be_bytes(),
                &[0, 0],
            ]
            .concat(),
        )
    };
    let mut png = [
        b"\x89PNG\r\n\x1a\n".to_vec(),
        chunk(
            b"IHDR",
            &[
                width.to_be_bytes().as_slice(),
                &height.to_be_bytes(),
                &[8, 6, 0, 0, 0],
            ]
            .concat(),
        ),
        chunk(
            b"acTL",
            &[frames.to_be_bytes(), 0u32.to_be_bytes()].concat(),
        ),
        control(0, 0, [width, height]),
        chunk(
            b"IDAT",
            &zero_zlib((1 + u64::from(width) * 4) * u64::from(height)),
        ),
    ]
    .concat();
    for index in 1..frames {
        png.extend(control(2 * index - 1, index % width, [1, 1]));
        png.extend(chunk(
            b"fdAT",
            &[(2 * index).to_be_bytes().as_slice(), &zero_zlib(5)].concat(),
        ));
    }
    png.extend(chunk(b"IEND", &[]));
    png
}
