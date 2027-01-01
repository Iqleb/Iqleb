pub(crate) fn png_declaring(width: u32, height: u32) -> Vec<u8> {
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);

    let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    png.extend(png_chunk(b"IHDR", &ihdr));
    png.extend(png_chunk(b"IDAT", &[]));
    png.extend(png_chunk(b"IEND", &[]));
    png
}

pub(crate) fn indexed_png(width: u32, palette: &[[u8; 4]], indices: &[u8]) -> Vec<u8> {
    let mut ihdr = width.to_be_bytes().to_vec();
    ihdr.extend_from_slice(&(indices.len() as u32 / width).to_be_bytes());
    ihdr.extend_from_slice(&[8, 3, 0, 0, 0]);

    let scanlines: Vec<u8> = indices
        .chunks(width as usize)
        .flat_map(|row| std::iter::once(0).chain(row.iter().copied()))
        .collect();
    let idat = stored_zlib(&scanlines);

    let plte: Vec<u8> = palette.iter().flat_map(|c| [c[0], c[1], c[2]]).collect();
    let trns: Vec<u8> = palette.iter().map(|c| c[3]).collect();

    let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    for (kind, data) in [
        (b"IHDR", ihdr),
        (b"PLTE", plte),
        (b"tRNS", trns),
        (b"IDAT", idat),
        (b"IEND", Vec::new()),
    ] {
        png.extend(png_chunk(kind, &data));
    }
    png
}

pub(crate) fn stored_zlib(raw: &[u8]) -> Vec<u8> {
    let len = raw.len() as u16;
    let mut out = vec![0x78, 0x01, 0x01];
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&(!len).to_le_bytes());
    out.extend_from_slice(raw);
    out.extend_from_slice(&adler32(raw).to_be_bytes());
    out
}

pub(crate) fn interlaced_gray_png(width: u32, height: u32) -> Vec<u8> {
    const PASSES: [(u32, u32, u32, u32); 7] = [
        (0, 0, 8, 8),
        (4, 0, 8, 8),
        (0, 4, 4, 8),
        (2, 0, 4, 4),
        (0, 2, 2, 4),
        (1, 0, 2, 2),
        (0, 1, 1, 2),
    ];
    let mut raw = Vec::new();
    for (x0, y0, dx, dy) in PASSES {
        if x0 >= width {
            continue;
        }
        for y in (y0..height).step_by(dy as usize) {
            raw.push(0);
            raw.extend(
                (x0..width)
                    .step_by(dx as usize)
                    .map(|x| (x * 7 + y * 13) as u8),
            );
        }
    }
    let mut ihdr = width.to_be_bytes().to_vec();
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 0, 0, 0, 1]);
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    for (kind, data) in [
        (b"IHDR", ihdr),
        (b"IDAT", stored_zlib(&raw)),
        (b"IEND", Vec::new()),
    ] {
        png.extend(png_chunk(kind, &data));
    }
    png
}

pub(crate) fn exif_chunk(orientation: u16) -> Vec<u8> {
    let mut tiff = b"II*\0".to_vec();
    tiff.extend_from_slice(&8u32.to_le_bytes());
    tiff.extend_from_slice(&1u16.to_le_bytes());
    for field in [0x112u16, 3] {
        tiff.extend_from_slice(&field.to_le_bytes());
    }
    tiff.extend_from_slice(&1u32.to_le_bytes());
    tiff.extend_from_slice(&orientation.to_le_bytes());
    tiff.extend_from_slice(&[0; 6]);
    png_chunk(b"eXIf", &tiff)
}

pub(crate) fn split_idat(png: &[u8], size: usize) -> Vec<u8> {
    let start = png.windows(4).position(|w| w == b"IDAT").unwrap() - 4;
    let length = u32::from_be_bytes(png[start..start + 4].try_into().unwrap()) as usize;
    let data = &png[start + 8..start + 8 + length];
    let pieces: Vec<u8> = data
        .chunks(size)
        .flat_map(|d| png_chunk(b"IDAT", d))
        .collect();
    [&png[..start], &pieces, &png[start + 12 + length..]].concat()
}

pub(crate) fn with_chunk(png: &[u8], chunk: &[u8], after_idat: bool) -> Vec<u8> {
    let at = if after_idat {
        png.len() - 12
    } else {
        png.windows(4).position(|w| w == b"IDAT").unwrap() - 4
    };
    [&png[..at], chunk, &png[at..]].concat()
}

pub(crate) fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + data.len());
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);

    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(kind);
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
    out
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let (a, b) = bytes.iter().fold((1u32, 0u32), |(a, b), &byte| {
        let a = (a + u32::from(byte)) % 65_521;
        (a, (b + a) % 65_521)
    });
    (b << 16) | a
}

pub(crate) fn orientation_tiff(value: u32, long: bool, big_endian: bool) -> Vec<u8> {
    let short = |v: u16| {
        if big_endian {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        }
    };
    let word = |v: u32| {
        if big_endian {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        }
    };
    let mut tiff = if big_endian {
        b"MM\0*".to_vec()
    } else {
        b"II*\0".to_vec()
    };
    tiff.extend(word(8));
    tiff.extend(short(1));
    tiff.extend(short(0x112));
    tiff.extend(short(if long { 4 } else { 3 }));
    tiff.extend(word(1));
    if long {
        tiff.extend(word(value));
    } else {
        tiff.extend(short(value as u16));
        tiff.extend([0, 0]);
    }
    tiff.extend(word(0));
    tiff
}

pub(crate) fn jpeg_with_exif_orientation(jpeg: &[u8], exif_orientation: u16) -> Vec<u8> {
    jpeg_with_tiff(
        jpeg,
        &orientation_tiff(u32::from(exif_orientation), false, false),
    )
}

pub(crate) fn jpeg_with_tiff(jpeg: &[u8], tiff: &[u8]) -> Vec<u8> {
    assert_eq!(&jpeg[..2], &[0xff, 0xd8], "fixture input is not a JPEG");

    let mut payload = b"Exif\x00\x00".to_vec();
    payload.extend_from_slice(tiff);

    let mut out = jpeg[..2].to_vec();
    out.extend_from_slice(&[0xff, 0xe1]);
    out.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(&payload);
    out.extend_from_slice(&jpeg[2..]);
    out
}

pub(crate) const EDGE_LAST_COLUMN: [u8; 3] = [150, 24, 147];

pub(crate) fn edge_jpeg(quartered: bool) -> Vec<u8> {
    let hex = if quartered {
        "\
        ffd8ffe000104a46494600010100000100010000ffdb0043000201010101010201010102020202020403020202020504\
        040304060506060605060606070908060709070606080b08090a0a0a0a0a06080b0c0b0a0c090a0a0affdb0043010202\
        02020202050303050a0706070a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a\
        0a0a0a0a0a0a0a0a0a0a0a0a0a0affc00011080010001803012200021101031101ffc400160001010100000000000000\
        000000000000000509ffc4001b100100000700000000000000000000000000020405073675b3ffc40015010101000000\
        00000000000000000000000907ffc4001b11000105010100000000000000000000000003050936b37374ffda000c0301\
        0002110311003f00c7300fe12b2bdbecfa87b896eb085becfa87b896eb082064a2f0c3e653514d8fda7bd774f33fffd9"
    } else {
        "\
        ffd8ffe000104a46494600010100000100010000ffdb0043000201010101010201010102020202020403020202020504\
        040304060506060605060606070908060709070606080b08090a0a0a0a0a06080b0c0b0a0c090a0a0affdb0043010202\
        02020202050303050a0706070a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a\
        0a0a0a0a0a0a0a0a0a0a0a0a0a0affc00011080010001803012100021101031101ffc400160001010100000000000000\
        000000000000000509ffc4001b100100000700000000000000000000000000020405073675b3ffc40015010101000000\
        00000000000000000000000907ffc4001b11000105010100000000000000000000000003050936b37374ffda000c0301\
        0002110311003f00c730fe12b2bdbecfa87b896eb082064a2f0c3e653514d8fda7bd774f32405f82c8af6fb3ea1ee25b\
        ac2081928bc30f994d45363f69ef5dd3ccffd9"
    };
    (0..hex.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).unwrap())
        .collect()
}

#[cfg(test)]
#[path = "fixtures/tests.rs"]
mod tests;
