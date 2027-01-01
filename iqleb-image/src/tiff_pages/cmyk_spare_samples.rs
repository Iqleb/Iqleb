use super::direct::{cmyk_to_rgb16, cmyk_to_rgb8};
use super::*;
use std::io::Cursor;
use tiff::encoder::{colortype, Compression, Predictor, TiffEncoder};

const WIDTH: u32 = 37;
const HEIGHT: u32 = 21;

#[derive(Clone, Copy)]
struct Spec {
    samples: u16,
    wide: bool,
    compression: Compression,
    predictor: u16,
    tile: Option<u32>,
    extra: u16,
    photometric: u32,
    declared: bool,
    planar: bool,
}

fn value(x: u32, y: u32, sample: u32, wide: bool) -> u16 {
    let base = (x * 7 + y * 13 + sample * 31 + x * y) % 256;
    if wide {
        (base * 257 + (x + y * 3 + sample) % 251) as u16
    } else {
        base as u16
    }
}

fn compressed(values: &[u16], spec: Spec, row: usize, rows: usize) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    let mut encoder = TiffEncoder::new(&mut out)
        .unwrap()
        .with_compression(spec.compression)
        .with_predictor(Predictor::None);
    let (width, height) = (row as u32, rows as u32);
    if spec.wide {
        let mut image = encoder
            .new_image::<colortype::Gray16>(width, height)
            .unwrap();
        image.rows_per_strip(height).unwrap();
        image.write_data(values).unwrap();
    } else {
        let narrow: Vec<u8> = values.iter().map(|value| *value as u8).collect();
        let mut image = encoder
            .new_image::<colortype::Gray8>(width, height)
            .unwrap();
        image.rows_per_strip(height).unwrap();
        image.write_data(&narrow).unwrap();
    }
    let bytes = out.into_inner();
    let mut decoder = Decoder::new(Cursor::new(bytes.clone())).unwrap();
    let offsets = decoder.get_tag_u64_vec(Tag::StripOffsets).unwrap();
    let counts = decoder.get_tag_u64_vec(Tag::StripByteCounts).unwrap();
    bytes[offsets[0] as usize..(offsets[0] + counts[0]) as usize].to_vec()
}

fn chunk(spec: Spec, left: u32, top: u32, width: u32, height: u32, plane: usize) -> Vec<u8> {
    let samples = if spec.planar {
        1
    } else {
        usize::from(spec.samples)
    };
    let mask = if spec.wide { 0xffff } else { 0xff };
    let mut values = Vec::new();
    for y in top..top + height {
        let start = values.len();
        for x in left..left + width {
            for sample in 0..samples {
                values.push(if x < WIDTH && y < HEIGHT {
                    let sample = (sample + plane) as u32;
                    if sample < 4 {
                        value(x, y, sample, spec.wide)
                    } else {
                        value(y, x, sample + 5, spec.wide)
                    }
                } else {
                    0
                });
            }
        }
        if spec.predictor == 2 {
            for index in (start + samples..values.len()).rev() {
                values[index] = values[index].wrapping_sub(values[index - samples]) & mask;
            }
        }
    }
    compressed(&values, spec, (width as usize) * samples, height as usize)
}

fn page(spec: Spec) -> Vec<u8> {
    let (unit_width, unit_height, units) = match spec.tile {
        Some(tile) => (tile, tile, WIDTH.div_ceil(tile) * HEIGHT.div_ceil(tile)),
        None => (WIDTH, 8, HEIGHT.div_ceil(8)),
    };
    let mut out = b"II\x2a\0\x08\0\0\0".to_vec();
    let (mut offsets, mut counts) = (Vec::new(), Vec::new());
    let planes = if spec.planar {
        usize::from(spec.samples)
    } else {
        1
    };
    for index in 0..units * planes as u32 {
        let (unit, plane) = (index % units, index as usize / units as usize);
        let (left, top) = match spec.tile {
            Some(tile) => (
                unit % WIDTH.div_ceil(tile) * tile,
                unit / WIDTH.div_ceil(tile) * tile,
            ),
            None => (0, unit * unit_height),
        };
        let height = if spec.tile.is_some() {
            unit_height
        } else {
            unit_height.min(HEIGHT - top)
        };
        let data = chunk(spec, left, top, unit_width, height, plane);
        offsets.push(out.len() as u32);
        counts.push(data.len() as u32);
        out.extend(data);
    }
    let compression = match spec.compression {
        Compression::Uncompressed => 1,
        Compression::Lzw => 5,
        Compression::Deflate(_) => 8,
        Compression::Packbits => 32773,
    };
    let samples = u32::from(spec.samples);
    let mut entries: Vec<(u16, u16, Vec<u32>)> = vec![
        (256, 4, vec![WIDTH]),
        (257, 4, vec![HEIGHT]),
        (
            258,
            3,
            vec![if spec.wide { 16 } else { 8 }; samples as usize],
        ),
        (259, 3, vec![compression]),
        (262, 3, vec![spec.photometric]),
        (277, 3, vec![samples]),
        (284, 3, vec![if spec.planar { 2 } else { 1 }]),
    ];
    if spec.tile.is_some() {
        entries.push((322, 4, vec![unit_width]));
        entries.push((323, 4, vec![unit_height]));
        entries.push((324, 4, offsets));
        entries.push((325, 4, counts));
    } else {
        entries.push((273, 4, offsets));
        entries.push((278, 4, vec![unit_height]));
        entries.push((279, 4, counts));
    }
    if spec.predictor == 2 {
        entries.push((317, 3, vec![2]));
    }
    if samples > 4 && spec.declared {
        entries.push((338, 3, vec![u32::from(spec.extra); samples as usize - 4]));
    }
    entries.sort_by_key(|entry| entry.0);
    let mut table = Vec::new();
    for (tag, kind, values) in entries {
        let mut bytes = Vec::new();
        for value in &values {
            if kind == 3 {
                bytes.extend_from_slice(&(*value as u16).to_le_bytes());
            } else {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
        if bytes.len() > 4 {
            bytes.resize(bytes.len().next_multiple_of(2), 0);
            let at = out.len() as u32;
            out.extend_from_slice(&bytes);
            bytes = at.to_le_bytes().to_vec();
        }
        bytes.resize(4, 0);
        table.extend_from_slice(&tag.to_le_bytes());
        table.extend_from_slice(&kind.to_le_bytes());
        table.extend_from_slice(&(values.len() as u32).to_le_bytes());
        table.extend_from_slice(&bytes);
    }
    let ifd = out.len() as u32;
    out.extend_from_slice(&((table.len() / 12) as u16).to_le_bytes());
    out.extend(table);
    out.extend_from_slice(&0u32.to_le_bytes());
    out[4..8].copy_from_slice(&ifd.to_le_bytes());
    out
}

fn convert(spec: Spec) -> Result<image::DynamicImage, ImageError> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cmyk.tif");
    std::fs::write(&path, page(spec)).unwrap();
    crate::decode_from_path(&path).map(|decoded| decoded.inner().clone())
}

const COMPRESSIONS: [Compression; 4] = [
    Compression::Uncompressed,
    Compression::Lzw,
    Compression::Deflate(tiff::encoder::compression::DeflateLevel::Balanced),
    Compression::Packbits,
];

fn plain(wide: bool) -> Spec {
    Spec {
        samples: 4,
        wide,
        compression: Compression::Uncompressed,
        predictor: 1,
        tile: None,
        extra: 0,
        photometric: 5,
        declared: true,
        planar: false,
    }
}

fn spare(samples: u16, wide: bool, compression: Compression, predictor: u16) -> Spec {
    Spec {
        samples,
        compression,
        predictor,
        ..plain(wide)
    }
}

#[test]
fn plain_cmyk_pages_convert_to_the_expected_rgb() {
    for wide in [false, true] {
        let image = convert(plain(wide)).unwrap();
        let mut expected = Vec::new();
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let cmyk = [0, 1, 2, 3].map(|sample| value(x, y, sample, wide));
                if wide {
                    expected.extend(cmyk_to_rgb16(cmyk));
                } else {
                    expected.extend(cmyk_to_rgb8(cmyk.map(|sample| sample as u8)).map(u16::from));
                }
            }
        }
        if wide {
            assert_eq!(image.to_rgb16().into_raw(), expected);
        } else {
            let narrow: Vec<u8> = expected.iter().map(|sample| *sample as u8).collect();
            assert_eq!(image.to_rgb8().into_raw(), narrow);
        }
    }
}

#[test]
fn spare_samples_with_or_without_the_horizontal_predictor_decode_like_plain_cmyk() {
    for wide in [false, true] {
        let reference = convert(plain(wide)).unwrap();
        for samples in [4, 5, 6] {
            for (kind, predictor) in [(0, 1), (1, 1), (2, 1), (3, 1), (1, 2), (2, 2)] {
                for tile in [None, Some(16)] {
                    let spec = Spec {
                        tile,
                        ..spare(samples, wide, COMPRESSIONS[kind], predictor)
                    };
                    let image = convert(spec).unwrap();
                    assert!(
                        image == reference,
                        "samples {samples} wide {wide} kind {kind} predictor {predictor} tile {tile:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_cmyk_page_with_a_declared_alpha_sample_is_not_read_as_spare() {
    for extra in [1, 2] {
        let spec = Spec {
            extra,
            ..spare(5, false, Compression::Lzw, 2)
        };
        assert!(convert(spec).is_err(), "extra {extra}");
    }
}

#[test]
fn an_undeclared_fifth_sample_is_still_refused_as_cmyk_with_alpha() {
    let undeclared = Spec {
        declared: false,
        ..spare(5, false, Compression::Lzw, 1)
    };
    assert!(convert(undeclared).is_err());
}

#[test]
fn an_rgb_page_with_five_samples_is_not_converted_as_cmyk() {
    let rgb = Spec {
        photometric: 2,
        ..spare(5, false, Compression::Uncompressed, 1)
    };
    let cmyk = spare(5, false, Compression::Uncompressed, 1);
    assert!(convert(rgb).ok() != convert(cmyk).ok());
}

#[test]
fn planar_cmyk_pages_with_spare_samples_stay_refused() {
    let planar = Spec {
        planar: true,
        ..spare(5, false, Compression::Uncompressed, 1)
    };
    assert!(convert(planar).is_err());
}
