type GifFrame<'a> = (u8, bool, [u16; 4], &'a [u8]);

pub fn disposal_gif() -> Vec<u8> {
    gif(&[
        (1, false, [0, 0, 4, 4], &[0; 16]),
        (2, false, [1, 1, 2, 2], &[1; 4]),
        (3, false, [0, 0, 2, 2], &[2; 4]),
        (0, true, [2, 2, 2, 2], &[3, 1, 1, 3]),
        (1, false, [3, 0, 1, 1], &[2]),
    ])
}

pub fn gif_with_undecodable_third_frame() -> Vec<u8> {
    gif(&[
        (1, false, [0, 0, 4, 4], &[0; 16]),
        (1, false, [1, 1, 2, 2], &[1; 4]),
        (1, false, [0, 0, 2, 2], &[2, 7, 2, 2]),
        (1, false, [0, 0, 1, 1], &[3]),
    ])
}

fn gif(frames: &[GifFrame]) -> Vec<u8> {
    let mut gif = b"GIF89a\x04\x00\x04\x00\x81\x00\x00".to_vec();
    gif.extend([200, 40, 40, 40, 200, 40, 40, 40, 200, 250, 250, 250]);
    for &(disposal, transparent, rectangle, pixels) in frames {
        gif.extend([0x21, 0xF9, 4, disposal << 2 | u8::from(transparent)]);
        gif.extend([0, 0, 3, 0, 0x2C]);
        gif.extend(rectangle.iter().flat_map(|value| value.to_le_bytes()));
        gif.extend([0, 2]);
        let mut data = Vec::new();
        let (mut bits, mut count) = (0u32, 0);
        for code in pixels.iter().flat_map(|&pixel| [4, pixel]).chain([5]) {
            bits |= u32::from(code) << count;
            count += 3;
            while count >= 8 {
                data.push(bits as u8);
                bits >>= 8;
                count -= 8;
            }
        }
        if count > 0 {
            data.push(bits as u8);
        }
        gif.push(data.len() as u8);
        gif.extend(data);
        gif.push(0);
    }
    gif.push(0x3B);
    gif
}

pub type WebpFrame = (u32, u32, u32, [u8; 4], u8);

pub fn animated_webp() -> Vec<u8> {
    webp(
        4,
        true,
        &[
            (0, 0, 4, [200, 40, 40, 255], 0),
            (2, 2, 2, [40, 200, 40, 128], 0),
            (0, 0, 2, [40, 40, 200, 255], 3),
            (2, 0, 2, [250, 250, 250, 255], 2),
        ],
    )
}

pub fn webp(canvas: u32, alpha: bool, frames: &[WebpFrame]) -> Vec<u8> {
    let side = (canvas - 1).to_le_bytes();
    let features = if alpha { 0x12 } else { 0x02 };
    let mut body = chunk(
        b"VP8X",
        &[[features, 0, 0, 0].as_slice(), &side[..3], &side[..3]].concat(),
    );
    body.extend(chunk(b"ANIM", &[0; 6]));
    for &(x, y, size, colour, flags) in frames {
        let mut still = Vec::new();
        image::codecs::webp::WebPEncoder::new_lossless(&mut still)
            .encode(
                &colour.repeat((size * size) as usize),
                size,
                size,
                image::ExtendedColorType::Rgba8,
            )
            .expect("encode a still WebP frame");
        let mut frame: Vec<u8> = [x / 2, y / 2, size - 1, size - 1, 100]
            .iter()
            .flat_map(|value| value.to_le_bytes().into_iter().take(3))
            .collect();
        frame.push(flags);
        frame.extend(&still[12..]);
        body.extend(chunk(b"ANMF", &frame));
    }
    riff(&body)
}

fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut chunk = [name.as_slice(), &(data.len() as u32).to_le_bytes(), data].concat();
    if data.len() % 2 == 1 {
        chunk.push(0);
    }
    chunk
}

pub const APNG_COLOURS: [[u8; 4]; 3] = [[220, 40, 40, 255], [40, 180, 60, 255], [40, 60, 220, 255]];

pub fn apng() -> Vec<u8> {
    apng_sized(8, 8, &APNG_COLOURS, false, None)
}

pub fn apng_with_profile(profile: &[u8]) -> Vec<u8> {
    apng_sized(8, 8, &APNG_COLOURS, false, Some(profile))
}

pub fn apng_with_hidden_default_image() -> Vec<u8> {
    apng_sized(8, 8, &APNG_COLOURS, true, None)
}

pub fn apng_declaring(width: u32, height: u32) -> Vec<u8> {
    apng_sized(width, height, &APNG_COLOURS, false, None)
}

pub type ApngFrame = ([u32; 4], u8, u8, [u8; 4]);

pub fn apng_with_disposals(width: u32, height: u32, frames: &[ApngFrame]) -> Vec<u8> {
    let frames: Vec<_> = frames
        .iter()
        .map(|&(rect, dispose, blend, colour)| (rect, dispose, blend, colour.to_vec()))
        .collect();
    apng_of_pixels(width, height, [8, 6], &frames)
}

pub type WideApngFrame = ([u32; 4], u8, u8, [u16; 4]);

pub fn apng_wide(width: u32, height: u32, colour_type: u8, frames: &[WideApngFrame]) -> Vec<u8> {
    let channels = match colour_type {
        0 => 1,
        4 => 2,
        2 => 3,
        _ => 4,
    };
    let frames: Vec<_> = frames
        .iter()
        .map(|&(rect, dispose, blend, samples)| {
            let pixel = samples[..channels].iter().flat_map(|s| s.to_be_bytes());
            (rect, dispose, blend, pixel.collect())
        })
        .collect();
    apng_of_pixels(width, height, [16, colour_type], &frames)
}

fn apng_of_pixels(
    width: u32,
    height: u32,
    depth_and_type: [u8; 2],
    frames: &[([u32; 4], u8, u8, Vec<u8>)],
) -> Vec<u8> {
    let header = [
        width.to_be_bytes().as_slice(),
        &height.to_be_bytes(),
        &depth_and_type,
        &[0, 0, 0],
    ]
    .concat();
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend(png_chunk(b"IHDR", &header));
    png.extend(png_chunk(
        b"acTL",
        &[frames.len() as u32, 0].map(u32::to_be_bytes).concat(),
    ));
    let mut sequence = 0u32;
    for (index, &([x, y, w, h], dispose, blend, ref pixel)) in frames.iter().enumerate() {
        let control = [
            sequence.to_be_bytes().as_slice(),
            &w.to_be_bytes(),
            &h.to_be_bytes(),
            &x.to_be_bytes(),
            &y.to_be_bytes(),
            &1u16.to_be_bytes(),
            &10u16.to_be_bytes(),
            &[dispose, blend],
        ]
        .concat();
        png.extend(png_chunk(b"fcTL", &control));
        sequence += 1;
        let row = [&[0u8][..], &pixel.repeat(w as usize)].concat();
        let data = zlib_stored(&row.repeat(h as usize));
        if index == 0 {
            png.extend(png_chunk(b"IDAT", &data));
        } else {
            png.extend(png_chunk(
                b"fdAT",
                &[&sequence.to_be_bytes()[..], &data].concat(),
            ));
            sequence += 1;
        }
    }
    png.extend(png_chunk(b"IEND", &[]));
    png
}

fn apng_sized(
    width: u32,
    height: u32,
    colours: &[[u8; 4]],
    hidden_default: bool,
    profile: Option<&[u8]>,
) -> Vec<u8> {
    let small = |colour: [u8; 4]| {
        let count = if width * height <= 4096 {
            width * height
        } else {
            1
        };
        let pixels = colour.repeat(count as usize);
        let row = (width as usize * 4).min(pixels.len());
        let raw: Vec<u8> = pixels
            .chunks(row)
            .flat_map(|line| [&[0u8][..], line].concat())
            .collect();
        zlib_stored(&raw)
    };
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let header = [
        width.to_be_bytes().as_slice(),
        &height.to_be_bytes(),
        &[8, 6, 0, 0, 0],
    ]
    .concat();
    png.extend(png_chunk(b"IHDR", &header));
    if let Some(profile) = profile {
        png.extend(png_chunk(
            b"iCCP",
            &[b"icc\0\0".as_slice(), &zlib_stored(profile)].concat(),
        ));
    }
    let frame_total = [colours.len() as u32, 0].map(u32::to_be_bytes).concat();
    png.extend(png_chunk(b"acTL", &frame_total));
    let mut sequence = 0u32;
    let frame_control = |sequence: &mut u32| {
        let data = [
            sequence.to_be_bytes().as_slice(),
            &width.to_be_bytes(),
            &height.to_be_bytes(),
            &[0; 8],
            &1u16.to_be_bytes(),
            &10u16.to_be_bytes(),
            &[0, 0],
        ]
        .concat();
        *sequence += 1;
        png_chunk(b"fcTL", &data)
    };
    if hidden_default {
        png.extend(png_chunk(b"IDAT", &small([255, 255, 255, 255])));
    }
    for (index, colour) in colours.iter().enumerate() {
        png.extend(frame_control(&mut sequence));
        if index == 0 && !hidden_default {
            png.extend(png_chunk(b"IDAT", &small(*colour)));
        } else {
            let data = [&sequence.to_be_bytes()[..], &small(*colour)].concat();
            sequence += 1;
            png.extend(png_chunk(b"fdAT", &data));
        }
    }
    png.extend(png_chunk(b"IEND", &[]));
    png
}

pub fn png_chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let crc = crc32(&[name.as_slice(), data].concat());
    [
        &(data.len() as u32).to_be_bytes()[..],
        name,
        data,
        &crc.to_be_bytes(),
    ]
    .concat()
}

pub fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
            (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg())
        })
    })
}

pub fn zlib_stored(raw: &[u8]) -> Vec<u8> {
    let (a, b) = raw.iter().fold((1u32, 0u32), |(a, b), byte| {
        let a = (a + u32::from(*byte)) % 65521;
        (a, (b + a) % 65521)
    });
    let mut stream = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = if raw.is_empty() {
        vec![raw]
    } else {
        raw.chunks(usize::from(u16::MAX)).collect()
    };
    for (index, block) in blocks.iter().enumerate() {
        stream.push(u8::from(index + 1 == blocks.len()));
        stream.extend((block.len() as u16).to_le_bytes());
        stream.extend((!(block.len() as u16)).to_le_bytes());
        stream.extend(*block);
    }
    stream.extend((b << 16 | a).to_be_bytes());
    stream
}

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const YELLOW: [u8; 4] = [255, 255, 0, 255];
const PURPLE: [u8; 4] = [128, 0, 128, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];

pub const ORIENTED_WEBP_FRAMES: [[[u8; 4]; 8]; 2] = [
    [RED, RED, GREEN, GREEN, BLUE, BLUE, YELLOW, YELLOW],
    [WHITE, RED, RED, RED, PURPLE, PURPLE, PURPLE, BLUE],
];

pub type OrientedWebpCase = (u16, (u32, u32), [usize; 8]);

pub const ORIENTED_WEBP_CASES: [OrientedWebpCase; 3] = [
    (6, (2, 4), [4, 0, 5, 1, 6, 2, 7, 3]),
    (5, (2, 4), [0, 4, 1, 5, 2, 6, 3, 7]),
    (2, (4, 2), [3, 2, 1, 0, 7, 6, 5, 4]),
];

pub fn oriented_webp(orientation: u16) -> Vec<u8> {
    oriented_webp_with_exif_prefix(orientation, &[])
}

pub fn oriented_webp_with_exif_prefix(orientation: u16, prefix: &[u8]) -> Vec<u8> {
    animated_webp_with_exif(&exif(orientation, prefix))
}

pub fn animated_webp_with_exif(exif: &[u8]) -> Vec<u8> {
    let mut body = chunk(b"VP8X", &[0x0a, 0, 0, 0, 3, 0, 0, 1, 0, 0]);
    body.extend(chunk(b"ANIM", &[0; 6]));
    for pixels in ORIENTED_WEBP_FRAMES {
        let mut frame = vec![0, 0, 0, 0, 0, 0, 3, 0, 0, 1, 0, 0, 100, 0, 0, 0];
        frame.extend(&lossless_still(&pixels)[12..]);
        body.extend(chunk(b"ANMF", &frame));
    }
    body.extend(chunk(b"EXIF", exif));
    riff(&body)
}

pub fn still_webp_with_exif(exif: &[u8]) -> Vec<u8> {
    let mut body = chunk(b"VP8X", &[0x08, 0, 0, 0, 3, 0, 0, 1, 0, 0]);
    body.extend(&lossless_still(&ORIENTED_WEBP_FRAMES[0])[12..]);
    body.extend(chunk(b"EXIF", exif));
    riff(&body)
}

pub fn oriented_still_webp(orientation: u16, prefix: &[u8]) -> Vec<u8> {
    still_webp_with_exif(&exif(orientation, prefix))
}

fn lossless_still(pixels: &[[u8; 4]; 8]) -> Vec<u8> {
    let mut still = Vec::new();
    image::codecs::webp::WebPEncoder::new_lossless(&mut still)
        .encode(&pixels.concat(), 4, 2, image::ExtendedColorType::Rgba8)
        .expect("encode a still WebP frame");
    still
}

fn exif(orientation: u16, prefix: &[u8]) -> Vec<u8> {
    let mut tiff = prefix.to_vec();
    tiff.extend([
        0x49, 0x49, 0x2a, 0x00, 8, 0, 0, 0, 1, 0, 0x12, 0x01, 3, 0, 1, 0, 0, 0,
    ]);
    tiff.extend(orientation.to_le_bytes());
    tiff.extend([0; 6]);
    tiff
}

fn riff(body: &[u8]) -> Vec<u8> {
    [
        b"RIFF".as_slice(),
        &(body.len() as u32 + 4).to_le_bytes(),
        b"WEBP",
        body,
    ]
    .concat()
}
