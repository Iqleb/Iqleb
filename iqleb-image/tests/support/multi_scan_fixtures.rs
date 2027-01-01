use image::codecs::jpeg::JpegEncoder;
use image::ExtendedColorType;

pub fn grey(width: u32, height: u32) -> Vec<u8> {
    let pixels: Vec<u8> = (0..width * height)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
        .collect();
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, 90)
        .encode(&pixels, width, height, ExtendedColorType::L8)
        .unwrap();
    jpeg
}

pub fn colour(side: u32) -> Vec<u8> {
    let pixels: Vec<u8> = (0..side * side * 3)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
        .collect();
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, 90)
        .encode(&pixels, side, side, ExtendedColorType::Rgb8)
        .unwrap();
    jpeg
}

pub fn marker_at(jpeg: &[u8], marker: u8) -> usize {
    let mut at = 2;
    loop {
        assert_eq!(jpeg[at], 0xff);
        if jpeg[at + 1] == marker {
            return at;
        }
        at += 2 + usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]));
    }
}

pub fn frame_end(jpeg: &[u8]) -> usize {
    let sof = marker_at(jpeg, 0xc0);
    sof + 2 + usize::from(u16::from_be_bytes([jpeg[sof + 2], jpeg[sof + 3]]))
}

pub fn entropy(jpeg: &[u8]) -> &[u8] {
    let sos = marker_at(jpeg, 0xda);
    let header = 2 + usize::from(u16::from_be_bytes([jpeg[sos + 2], jpeg[sos + 3]]));
    &jpeg[sos + header..jpeg.len() - 2]
}

pub fn scan(component: u8, jpeg: &[u8]) -> Vec<u8> {
    [
        &[0xff, 0xda, 0, 8, 1, component, 0, 0, 0x3f, 0][..],
        entropy(jpeg),
    ]
    .concat()
}

pub fn one_scan_per_component(side: u32, chroma_side: u32, luma_sampling: u8) -> Vec<u8> {
    let luma = grey(side, side);
    let blue = grey(chroma_side, chroma_side);
    let red = grey(chroma_side, chroma_side);
    let width = (side as u16).to_be_bytes();
    let frame = [
        &[0xff, 0xc0, 0, 17, 8][..],
        &width,
        &width,
        &[3, 1, luma_sampling, 0, 2, 0x11, 0, 3, 0x11, 0],
    ]
    .concat();
    [
        &luma[..marker_at(&luma, 0xc0)],
        &frame,
        &luma[frame_end(&luma)..marker_at(&luma, 0xda)],
        &scan(1, &luma),
        &scan(2, &blue),
        &scan(3, &red),
        &[0xff, 0xd9],
    ]
    .concat()
}

pub fn subsampled() -> Vec<u8> {
    one_scan_per_component(16, 8, 0x22)
}

pub fn unsubsampled() -> Vec<u8> {
    one_scan_per_component(16, 16, 0x11)
}

pub fn extended(mut jpeg: Vec<u8>) -> Vec<u8> {
    let sof = marker_at(&jpeg, 0xc0);
    jpeg[sof + 1] = 0xc1;
    jpeg
}
