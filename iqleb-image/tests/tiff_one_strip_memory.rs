use std::io::Cursor;
use std::path::PathBuf;

use iqleb_image::{decode_for_inspection, decode_from_path, ColorType};
use tiff::encoder::{colortype, TiffEncoder};

fn one_strip(width: u32, height: u32, rgb16: bool) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("strip.tif");
    let mut bytes = Cursor::new(Vec::new());
    {
        let mut encoder = TiffEncoder::new(&mut bytes).unwrap();
        if rgb16 {
            let pixels = vec![0x1234u16; width as usize * height as usize * 3];
            let mut image = encoder
                .new_image::<colortype::RGB16>(width, height)
                .unwrap();
            image.rows_per_strip(height).unwrap();
            image.write_data(&pixels).unwrap();
        } else {
            let pixels = vec![0x56u8; width as usize * height as usize * 3];
            let mut image = encoder.new_image::<colortype::RGB8>(width, height).unwrap();
            image.rows_per_strip(height).unwrap();
            image.write_data(&pixels).unwrap();
        }
    }
    std::fs::write(&path, bytes.into_inner()).unwrap();
    (dir, path)
}

#[test]
fn a_36_megapixel_16_bit_rgb_tiff_in_one_strip_converts_and_inspects() {
    let (_dir, path) = one_strip(7360, 4912, true);
    let image = decode_from_path(&path).unwrap();
    assert_eq!((image.width(), image.height()), (7360, 4912));
    assert_eq!(image.color_type(), ColorType::Rgb16);
    drop(image);
    let inspected = decode_for_inspection(&path, None).unwrap();
    assert_eq!((inspected.width(), inspected.height()), (7360, 4912));
    assert_eq!(inspected.color_type(), ColorType::Rgb16);
}

#[test]
fn an_8000_by_8000_8_bit_rgb_tiff_in_one_strip_decodes() {
    let (_dir, path) = one_strip(8000, 8000, false);
    let image = decode_from_path(&path).unwrap();
    assert_eq!((image.width(), image.height()), (8000, 8000));
    assert_eq!(image.color_type(), ColorType::Rgb8);
}
