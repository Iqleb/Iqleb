use crate::support::{ensure, with_conversions, Rng};
use iqleb_core::OutputFormat;
use std::io::Write;
use std::path::{Path, PathBuf};

const IMAGE_WIDTH: u32 = 512;
const IMAGE_HEIGHT: u32 = 384;

pub fn image_bmp() -> PathBuf {
    ensure("image.bmp", write_bmp)
}

pub fn image_fixtures() -> Vec<(&'static str, PathBuf)> {
    with_conversions("bmp", image_bmp(), "image", &image_targets())
}

pub fn image_targets() -> [OutputFormat; 6] {
    [
        OutputFormat::Png,
        OutputFormat::Webp,
        OutputFormat::Jpeg,
        OutputFormat::Tiff,
        OutputFormat::Bmp,
        OutputFormat::Qoi,
    ]
}

fn write_bmp(path: &Path) {
    let row_bytes = (IMAGE_WIDTH * 3).next_multiple_of(4);
    let pixel_bytes = row_bytes * IMAGE_HEIGHT;
    let mut out = b"BM".to_vec();
    out.extend((54 + pixel_bytes).to_le_bytes());
    out.extend([0; 4]);
    out.extend(54u32.to_le_bytes());
    out.extend(40u32.to_le_bytes());
    out.extend(IMAGE_WIDTH.to_le_bytes());
    out.extend(IMAGE_HEIGHT.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(24u16.to_le_bytes());
    out.extend([0; 4]);
    out.extend(pixel_bytes.to_le_bytes());
    out.extend([0; 16]);
    let mut rng = Rng::new(11);
    for y in 0..IMAGE_HEIGHT {
        let start = out.len();
        for x in 0..IMAGE_WIDTH {
            let noise = rng.below(16) as u32;
            out.push(((x / 2 + noise) % 256) as u8);
            out.push(((y / 2 + noise) % 256) as u8);
            out.push(((x + y) / 4 % 256) as u8);
        }
        out.resize(start + row_bytes as usize, 0);
    }
    std::fs::File::create(path)
        .and_then(|mut file| file.write_all(&out))
        .expect("write bmp");
}
