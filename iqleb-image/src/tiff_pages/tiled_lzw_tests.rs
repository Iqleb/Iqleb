use super::*;
use std::io::Cursor;
use tiff::encoder::{colortype, Compression, Predictor, TiffEncoder};

fn tile_strip(
    tile: u32,
    samples: u16,
    bits: u16,
    pixels: &[u8],
    compression: Compression,
    predictor: Predictor,
) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    let mut encoder = TiffEncoder::new(&mut out)
        .unwrap()
        .with_compression(compression)
        .with_predictor(predictor);
    let wide: Vec<u16> = pixels
        .chunks(2)
        .map(|pair| u16::from_le_bytes([pair[0], *pair.get(1).unwrap_or(&0)]))
        .collect();
    match (samples, bits) {
        (1, 8) => {
            let mut image = encoder.new_image::<colortype::Gray8>(tile, tile).unwrap();
            image.rows_per_strip(tile).unwrap();
            image.write_data(pixels).unwrap();
        }
        (1, 16) => {
            let mut image = encoder.new_image::<colortype::Gray16>(tile, tile).unwrap();
            image.rows_per_strip(tile).unwrap();
            image.write_data(&wide).unwrap();
        }
        _ => {
            let mut image = encoder.new_image::<colortype::RGB8>(tile, tile).unwrap();
            image.rows_per_strip(tile).unwrap();
            image.write_data(pixels).unwrap();
        }
    }
    let bytes = out.into_inner();
    let mut decoder = Decoder::new(Cursor::new(bytes.clone())).unwrap();
    let offsets = decoder.get_tag_u64_vec(Tag::StripOffsets).unwrap();
    let counts = decoder.get_tag_u64_vec(Tag::StripByteCounts).unwrap();
    assert_eq!(offsets.len(), 1);
    bytes[offsets[0] as usize..(offsets[0] + counts[0]) as usize].to_vec()
}

fn tiled_page(
    width: u32,
    height: u32,
    tile: u32,
    samples: u16,
    bits: u16,
    compression: Compression,
    predictor: Predictor,
) -> Vec<u8> {
    let pixel_bytes = usize::from(samples) * usize::from(bits / 8);
    let value = |x: u32, y: u32, byte: usize| ((x * 2 + y + byte as u32 * 31) % 251) as u8;
    let across = width.div_ceil(tile);
    let down = height.div_ceil(tile);
    let mut out = b"II\x2a\0\x08\0\0\0".to_vec();
    let mut offsets = Vec::new();
    let mut counts = Vec::new();
    for tile_y in 0..down {
        for tile_x in 0..across {
            let mut pixels = Vec::new();
            for y in 0..tile {
                for x in 0..tile {
                    let (x, y) = (tile_x * tile + x, tile_y * tile + y);
                    for byte in 0..pixel_bytes {
                        pixels.push(if x < width && y < height {
                            value(x, y, byte)
                        } else {
                            0
                        });
                    }
                }
            }
            let strip = tile_strip(tile, samples, bits, &pixels, compression, predictor);
            offsets.push(out.len() as u32);
            counts.push(strip.len() as u32);
            out.extend(strip);
        }
    }
    let count = offsets.len() as u32;
    let arrays_at = out.len() as u32;
    for value in offsets.iter().chain(&counts) {
        out.extend_from_slice(&value.to_le_bytes());
    }
    let bits_at = out.len() as u32;
    for _ in 0..samples {
        out.extend_from_slice(&bits.to_le_bytes());
    }
    let lzw = !matches!(compression, Compression::Uncompressed);
    let mut entries: Vec<(u16, u16, u32, u32)> = vec![
        (256, 4, 1, width),
        (257, 4, 1, height),
        (
            258,
            3,
            u32::from(samples),
            if samples == 1 {
                u32::from(bits)
            } else {
                bits_at
            },
        ),
        (259, 3, 1, if lzw { 5 } else { 1 }),
        (262, 3, 1, if samples == 1 { 1 } else { 2 }),
        (277, 3, 1, u32::from(samples)),
        (284, 3, 1, 1),
        (322, 4, 1, tile),
        (323, 4, 1, tile),
        (
            324,
            4,
            count,
            if count == 1 { offsets[0] } else { arrays_at },
        ),
        (
            325,
            4,
            count,
            if count == 1 {
                counts[0]
            } else {
                arrays_at + 4 * count
            },
        ),
    ];
    if lzw && matches!(predictor, Predictor::Horizontal) {
        entries.push((317, 3, 1, 2));
    }
    fixture::with_directory(out, entries)
}

fn decoded(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), ImageError> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tiled.tif");
    std::fs::write(&path, bytes).unwrap();
    decode_page(&path, 0).map(|image| image.to_rgba8())
}

const SHAPES: [(u32, u32, u32); 7] = [
    (96, 64, 32),
    (97, 61, 32),
    (33, 33, 16),
    (40, 40, 16),
    (17, 23, 16),
    (20, 20, 64),
    (32, 32, 32),
];

#[test]
fn tiled_lzw_pages_decode_like_the_same_tiles_stored_uncompressed() {
    for (samples, bits) in [(1, 8), (1, 16), (3, 8)] {
        for predictor in [Predictor::None, Predictor::Horizontal] {
            for (width, height, tile) in SHAPES {
                let reference = decoded(&tiled_page(
                    width,
                    height,
                    tile,
                    samples,
                    bits,
                    Compression::Uncompressed,
                    Predictor::None,
                ))
                .unwrap();
                let lzw = decoded(&tiled_page(
                    width,
                    height,
                    tile,
                    samples,
                    bits,
                    Compression::Lzw,
                    predictor,
                ));
                assert!(
                    lzw.as_ref().ok() == Some(&reference),
                    "{width}x{height} tile {tile} samples {samples} bits {bits} {predictor:?}: {:?}",
                    lzw.map(|_| ())
                );
            }
        }
    }
}
