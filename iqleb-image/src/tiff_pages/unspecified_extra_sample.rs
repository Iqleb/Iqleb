use std::io::Cursor;
use tiff::encoder::{colortype, Compression, Predictor, TiffEncoder};
use tiff::tags::ExtraSamples;

const WIDTH: u32 = 5;
const HEIGHT: u32 = 3;
const PREDICTOR_TAG: u16 = 317;

fn samples(wide: bool) -> Vec<u16> {
    let mask = if wide { 0xffff } else { 0xff };
    (0..WIDTH * HEIGHT * 4)
        .map(|index| ((index * 4_099 + 17) & mask) as u16)
        .collect()
}

fn differenced(values: &[u16], wide: bool) -> Vec<u16> {
    let mask = if wide { 0xffff } else { 0xff };
    let mut out = values.to_vec();
    for row in out.as_chunks_mut::<{ WIDTH as usize * 4 }>().0 {
        for index in (4..row.len()).rev() {
            row[index] = row[index].wrapping_sub(row[index - 4]) & mask;
        }
    }
    out
}

fn page(compression: Compression, predictor: u16, wide: bool, extra: ExtraSamples) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    let mut encoder = TiffEncoder::new(&mut out)
        .unwrap()
        .with_compression(compression)
        .with_predictor(Predictor::None);
    let values = samples(wide);
    let stored = if predictor == 2 {
        differenced(&values, wide)
    } else {
        values
    };
    if wide {
        let mut image = encoder
            .new_image::<colortype::RGB16>(WIDTH, HEIGHT)
            .unwrap();
        image.extra_samples(&[extra]).unwrap();
        image.write_data(&stored).unwrap();
    } else {
        let narrow: Vec<u8> = stored.iter().map(|value| *value as u8).collect();
        let mut image = encoder.new_image::<colortype::RGB8>(WIDTH, HEIGHT).unwrap();
        image.extra_samples(&[extra]).unwrap();
        image.write_data(&narrow).unwrap();
    }
    let mut bytes = out.into_inner();
    let ifd = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    let entries = u16::from_le_bytes([bytes[ifd], bytes[ifd + 1]]) as usize;
    for entry in (0..entries).map(|index| ifd + 2 + index * 12) {
        if bytes[entry..entry + 2] == PREDICTOR_TAG.to_le_bytes() {
            bytes[entry + 8..entry + 10].copy_from_slice(&predictor.to_le_bytes());
        }
    }
    bytes
}

fn convert(bytes: &[u8]) -> crate::DecodedImage {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("spare.tif");
    std::fs::write(&path, bytes).unwrap();
    crate::decode_from_path(&path).unwrap()
}

fn colour(wide: bool) -> Vec<u16> {
    samples(wide)
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|pixel| pixel[..3].to_vec())
        .collect()
}

fn assert_colour(image: &crate::DecodedImage, wide: bool) {
    if wide {
        assert_eq!(image.inner().to_rgb16().into_raw(), colour(true));
    } else {
        let narrow: Vec<u8> = colour(false).iter().map(|value| *value as u8).collect();
        assert_eq!(image.inner().to_rgb8().into_raw(), narrow);
    }
}

const COMPRESSIONS: [Compression; 3] = [
    Compression::Lzw,
    Compression::Deflate(tiff::encoder::compression::DeflateLevel::Balanced),
    Compression::Uncompressed,
];

#[test]
fn unspecified_extra_sample_with_predictor_two_decodes_to_the_colour_channels() {
    for compression in COMPRESSIONS {
        for wide in [false, true] {
            let bytes = page(compression, 2, wide, ExtraSamples::Unspecified);
            assert_colour(&convert(&bytes), wide);
        }
    }
}

#[test]
fn unaffected_combinations_keep_decoding_to_the_colour_channels() {
    for compression in COMPRESSIONS {
        for wide in [false, true] {
            let bytes = page(compression, 1, wide, ExtraSamples::Unspecified);
            assert_colour(&convert(&bytes), wide);
        }
    }
    for predictor in [1, 2] {
        let bytes = page(
            Compression::Lzw,
            predictor,
            true,
            ExtraSamples::UnassociatedAlpha,
        );
        assert_eq!(
            convert(&bytes).inner().to_rgba16().into_raw(),
            samples(true)
        );
    }
}
