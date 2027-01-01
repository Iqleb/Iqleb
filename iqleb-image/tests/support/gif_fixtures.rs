#![allow(dead_code)]

use std::path::Path;

use iqleb_image::{decode_failure_text, decode_frames, frame_count, ImageError};

pub fn one_pixel_frame(width: u16, height: u16) -> Vec<u8> {
    let mut out = b"GIF89a".to_vec();
    out.extend(width.to_le_bytes());
    out.extend(height.to_le_bytes());
    out.extend([0x80, 0, 0, 0, 0, 0, 255, 255, 255]);
    out.extend([0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0]);
    out.extend([0x02, 0x02, 0x44, 0x01, 0x00, 0x3B]);
    out
}

pub fn solid_frame(canvas: (u16, u16), (width, height): (u16, u16)) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let palette = [0, 0, 0, 255, 255, 255];
        let mut encoder = gif::Encoder::new(&mut out, canvas.0, canvas.1, &palette).unwrap();
        let pixels = vec![1u8; usize::from(width) * usize::from(height)];
        encoder
            .write_frame(&gif::Frame::from_indexed_pixels(
                width, height, pixels, None,
            ))
            .unwrap();
    }
    out
}

pub fn lzw(pixels: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let (mut bits, mut count) = (0u32, 0);
    let codes = pixels
        .chunks(250)
        .flat_map(|run| std::iter::once(256u16).chain(run.iter().map(|&pixel| u16::from(pixel))))
        .chain([257]);
    for code in codes {
        bits |= u32::from(code) << count;
        count += 9;
        while count >= 8 {
            out.push(bits as u8);
            bits >>= 8;
            count -= 8;
        }
    }
    if count > 0 {
        out.push(bits as u8);
    }
    out
}

pub fn failure_text(error: &ImageError) -> String {
    match error {
        ImageError::InvalidImage { source, .. } | ImageError::InvalidImageData { source, .. } => {
            decode_failure_text(source)
        }
        other => other.to_string(),
    }
}

pub fn frames_read(path: &Path) -> Result<usize, String> {
    let counted = frame_count(path).map_err(|e| failure_text(&e))?;
    let mut decoded = 0;
    decode_frames(path, |frame| {
        frame.unwrap();
        decoded += 1;
        true
    })
    .map_err(|e| failure_text(&e))?;
    assert_eq!(counted, decoded);
    Ok(counted)
}
