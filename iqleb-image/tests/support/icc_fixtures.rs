use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::codecs::tiff::TiffDecoder;
use image::{ExtendedColorType, ImageDecoder, ImageEncoder, ImageReader};

fn s15(values: &[f64]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|v| ((v * 65536.0).round() as i32).to_be_bytes())
        .collect()
}

fn xyz(values: &[f64]) -> Vec<u8> {
    [b"XYZ \0\0\0\0".to_vec(), s15(values)].concat()
}

pub fn icc_profile(color_space: &[u8; 4]) -> Vec<u8> {
    let gamma = [
        b"curv\0\0\0\0".to_vec(),
        1u32.to_be_bytes().to_vec(),
        563u16.to_be_bytes().to_vec(),
    ]
    .concat();
    let description = [
        b"desc\0\0\0\0".to_vec(),
        11u32.to_be_bytes().to_vec(),
        b"Display P3\0".to_vec(),
        vec![0; 78],
    ]
    .concat();
    let tags: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (b"desc", description),
        (b"cprt", b"text\0\0\0\0none\0".to_vec()),
        (b"wtpt", xyz(&[0.9642, 1.0, 0.8249])),
        (b"rXYZ", xyz(&[0.5151, 0.2412, -0.0011])),
        (b"gXYZ", xyz(&[0.2920, 0.6922, 0.0419])),
        (b"bXYZ", xyz(&[0.1571, 0.0666, 0.7841])),
        (b"rTRC", gamma.clone()),
        (b"gTRC", gamma.clone()),
        (b"bTRC", gamma),
    ];
    let offset = 128 + 4 + 12 * tags.len();
    let (mut table, mut body) = (Vec::new(), Vec::new());
    for (signature, data) in &tags {
        body.resize(body.len().next_multiple_of(4), 0);
        table.extend_from_slice(*signature);
        table.extend_from_slice(&((offset + body.len()) as u32).to_be_bytes());
        table.extend_from_slice(&(data.len() as u32).to_be_bytes());
        body.extend_from_slice(data);
    }
    let mut profile = Vec::new();
    profile.extend_from_slice(&((offset + body.len()) as u32).to_be_bytes());
    profile.extend_from_slice(b"lcms");
    profile.extend_from_slice(&0x0210_0000u32.to_be_bytes());
    profile.extend_from_slice(b"mntr");
    profile.extend_from_slice(color_space);
    profile.extend_from_slice(b"XYZ ");
    profile.extend_from_slice(&[0; 12]);
    profile.extend_from_slice(b"acsp");
    profile.extend_from_slice(&[0; 28]);
    profile.extend_from_slice(&s15(&[0.9642, 1.0, 0.8249]));
    profile.extend_from_slice(&[0; 48]);
    profile.extend_from_slice(&(tags.len() as u32).to_be_bytes());
    profile.extend_from_slice(&table);
    profile.extend_from_slice(&body);
    profile
}

pub fn rgb_profile() -> Vec<u8> {
    icc_profile(b"RGB ")
}

pub fn gray_profile() -> Vec<u8> {
    icc_profile(b"GRAY")
}

pub fn tagged_png(color: ExtendedColorType, profile: &[u8]) -> Vec<u8> {
    let channels = match color {
        ExtendedColorType::L8 => 1,
        ExtendedColorType::Rgb8 => 3,
        _ => 4,
    };
    let pixels: Vec<u8> = (0..16 * 16 * channels).map(|i| (i * 7) as u8).collect();
    let mut out = Vec::new();
    let mut encoder = PngEncoder::new(&mut out);
    encoder.set_icc_profile(profile.to_vec()).unwrap();
    encoder.write_image(&pixels, 16, 16, color).unwrap();
    out
}

pub fn tagged_jpeg(profile: &[u8]) -> Vec<u8> {
    let pixels: Vec<u8> = (0..16 * 16 * 3).map(|i| (i * 5) as u8).collect();
    let mut out = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut out, 95);
    encoder.set_icc_profile(profile.to_vec()).unwrap();
    encoder
        .write_image(&pixels, 16, 16, ExtendedColorType::Rgb8)
        .unwrap();
    out
}

pub fn with_exif(jpeg: &[u8]) -> Vec<u8> {
    let segment = b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
    let mut out = jpeg[..2].to_vec();
    out.extend_from_slice(&[0xff, 0xe1]);
    out.extend_from_slice(&((segment.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(segment);
    out.extend_from_slice(&jpeg[2..]);
    out
}

pub fn profile_of(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        return TiffDecoder::new(Cursor::new(bytes))
            .unwrap()
            .icc_profile()
            .unwrap();
    }
    ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .unwrap()
        .into_decoder()
        .unwrap()
        .icc_profile()
        .unwrap()
}
