#[path = "support/animation_fixtures.rs"]
#[allow(dead_code)]
mod animation_fixtures;
#[path = "../src/fixtures.rs"]
#[allow(dead_code)]
mod fixtures;

use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::{DynamicImage, ImageFormat, Luma, LumaA, Rgb, Rgba};
use iqleb_image::{decode_frames, decode_from_memory, decode_from_path};

fn collect_pngs(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect_pngs(&path, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("png") {
            out.push(path);
        }
    }
}

fn reference_pixels(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
    let decoder = image::codecs::png::PngDecoder::new(Cursor::new(bytes)).unwrap();
    let image = DynamicImage::from_decoder(decoder).unwrap();
    (image.width(), image.height(), image.into_bytes())
}

fn actual_raw_pixels(decoded: &iqleb_image::DecodedImage) -> (u32, u32, Vec<u8>) {
    let encoded = iqleb_image::encode_to_memory(
        iqleb_image::EncodeFormat::Png,
        decoded,
        iqleb_image::ImageOptions::default(),
    )
    .unwrap();
    let (rw, rh, raw) = reference_pixels(&encoded);
    assert_eq!((rw, rh), (decoded.width(), decoded.height()));
    (rw, rh, raw)
}

#[test]
fn valid_repository_png_fixtures_decode_byte_identical_to_image_default() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut paths = Vec::new();
    collect_pngs(&manifest_dir.join("tests/support"), &mut paths);
    collect_pngs(&manifest_dir.join("../core/tests/fixtures"), &mut paths);
    assert!(!paths.is_empty());
    for path in paths {
        let bytes = std::fs::read(&path).unwrap();
        let expected = reference_pixels(&bytes);
        let decoded_mem = decode_from_memory(&bytes).unwrap();
        let decoded_path = decode_from_path(&path).unwrap();
        assert_eq!(
            actual_raw_pixels(&decoded_mem),
            expected,
            "{}",
            path.display()
        );
        assert_eq!(
            actual_raw_pixels(&decoded_path),
            expected,
            "{}",
            path.display()
        );
        assert_eq!(decoded_mem.to_rgba8(), decoded_path.to_rgba8());
    }
}

#[test]
fn valid_generated_pngs_and_apng_decode_byte_identical_to_image_default() {
    let images: Vec<DynamicImage> = vec![
        image::ImageBuffer::from_fn(19, 13, |x, y| Luma([(x * 11 + y * 5) as u8])).into(),
        image::ImageBuffer::from_fn(19, 13, |x, y| {
            LumaA([(x * 11) as u8, if (x + y) % 2 == 0 { 255 } else { 100 }])
        })
        .into(),
        image::ImageBuffer::from_fn(19, 13, |x, y| Rgb([(x * 9) as u8, (y * 17) as u8, 42])).into(),
        image::ImageBuffer::from_fn(19, 13, |x, y| {
            Rgba([(x * 9) as u8, (y * 17) as u8, 42, (x + y) as u8 * 5])
        })
        .into(),
        image::ImageBuffer::from_fn(19, 13, |x, y| Luma([(x * 1000 + y * 500) as u16])).into(),
        image::ImageBuffer::from_fn(19, 13, |x, y| LumaA([(x * 1200) as u16, (y * 3000) as u16]))
            .into(),
        image::ImageBuffer::from_fn(19, 13, |x, y| {
            Rgb([(x * 2000) as u16, (y * 3000) as u16, 40_000])
        })
        .into(),
        image::ImageBuffer::from_fn(19, 13, |x, y| {
            Rgba([(x * 2000) as u16, (y * 3000) as u16, 40_000, 50_000])
        })
        .into(),
    ];
    let mut blobs: Vec<Vec<u8>> = images
        .into_iter()
        .map(|img| {
            let mut out = Cursor::new(Vec::new());
            img.write_to(&mut out, ImageFormat::Png).unwrap();
            out.into_inner()
        })
        .collect();
    blobs.push(fixtures::interlaced_gray_png(23, 17));
    blobs.push(fixtures::indexed_png(
        4,
        &[[10, 20, 30, 255], [40, 50, 60, 128], [70, 80, 90, 0]],
        &[0, 1, 2, 0, 1, 2, 0, 1, 2, 0, 1, 2],
    ));
    blobs.push(fixtures::split_idat(&blobs[2], 64));

    for (index, bytes) in blobs.iter().enumerate() {
        let expected = reference_pixels(bytes);
        let decoded = decode_from_memory(bytes).unwrap();
        assert_eq!(actual_raw_pixels(&decoded), expected, "blob {index}");
    }

    let dir = tempfile::tempdir().unwrap();
    let apng_bytes = animation_fixtures::apng();
    let apng_path = dir.path().join("anim.png");
    std::fs::write(&apng_path, &apng_bytes).unwrap();
    let mut actual_frames = Vec::new();
    decode_frames(&apng_path, |frame| {
        actual_frames.push(frame.unwrap().to_rgba8());
        true
    })
    .unwrap();
    let decoder = image::codecs::png::PngDecoder::new(Cursor::new(&apng_bytes)).unwrap();
    assert!(decoder.is_apng().unwrap());
    let expected_frames: Vec<(u32, u32, Vec<u8>)> =
        image::AnimationDecoder::into_frames(decoder.apng().unwrap())
            .map(|frame| {
                let buf = frame.unwrap().into_buffer();
                (buf.width(), buf.height(), buf.into_raw())
            })
            .collect();
    assert_eq!(actual_frames, expected_frames);
}
