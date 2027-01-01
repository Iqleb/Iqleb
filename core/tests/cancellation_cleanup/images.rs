use std::io::Write;
use std::path::{Path, PathBuf};

use iqleb_core::{
    convert_images_to_icon, convert_images_to_pdf, ConversionCancellation, ConvertOptions,
    ConvertReport, IqlebError, OnExisting, OutputFormat, Progress,
};
use tempfile::TempDir;

use super::{converted, sweep_every_route, KEPT};

fn check(input: &Path) {
    let sweep = sweep_every_route(input, &ConvertOptions::default());
    println!("{}: {sweep:?}", input.display());
}

fn png(dir: &Path) -> PathBuf {
    let path = dir.join("source.png");
    let pixels = (0..64 * 64 * 4).map(|i| (i % 251) as u8).collect();
    let image = iqleb_image::DecodedImage::from_rgba8(64, 64, pixels).unwrap();
    iqleb_image::encode_to_path(&path, &image, iqleb_image::ImageOptions::default()).unwrap();
    path
}

fn check_converted(to: OutputFormat) {
    let dir = TempDir::new().unwrap();
    let source = std::fs::read(png(dir.path())).unwrap();
    let inputs = TempDir::new().unwrap();
    check(&converted(inputs.path(), "in.png", &source, to));
}

#[test]
fn png_routes_clean_up() {
    let dir = TempDir::new().unwrap();
    check(&png(dir.path()));
}

#[test]
fn jpeg_routes_clean_up() {
    check_converted(OutputFormat::Jpeg);
}

#[test]
fn webp_routes_clean_up() {
    check_converted(OutputFormat::Webp);
}

#[test]
fn tiff_routes_clean_up() {
    check_converted(OutputFormat::Tiff);
}

#[test]
fn gif_routes_clean_up() {
    check_converted(OutputFormat::Gif);
}

#[test]
fn bmp_routes_clean_up() {
    check_converted(OutputFormat::Bmp);
}

#[test]
fn svg_routes_clean_up() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("in.svg");
    std::fs::write(
        &path,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><rect width="32" height="32" fill="#f00"/></svg>"##,
    )
    .unwrap();
    check(&path);
}

type Combine = fn(
    &[PathBuf],
    &Path,
    &ConvertOptions,
    OnExisting,
    &ConversionCancellation,
    &mut dyn FnMut(Progress),
) -> Result<ConvertReport, IqlebError>;

fn check_combined(combine: Combine, to: OutputFormat) {
    let sources = TempDir::new().unwrap();
    let first = png(sources.path());
    let second = sources.path().join("second.png");
    std::fs::copy(&first, &second).unwrap();
    let inputs = [first, second];
    let options = ConvertOptions {
        to,
        ..ConvertOptions::default()
    };
    for (cancel_first, existing) in [(true, false), (true, true), (false, false), (false, true)] {
        let dir = TempDir::new().unwrap();
        let output = dir.path().join(format!("out.{}", to.extension()));
        if existing {
            std::fs::write(&output, KEPT).unwrap();
        }
        let cancellation = ConversionCancellation::new();
        if cancel_first {
            cancellation.cancel();
        }
        let from_callback = cancellation.clone();
        let result = combine(
            &inputs,
            &output,
            &options,
            OnExisting::Replace,
            &cancellation,
            &mut |_| from_callback.cancel(),
        );
        let error = result.expect_err("a cancelled combine must not report success");
        assert_eq!(error.kind(), "cancelled", "{error}");
        assert_eq!(
            std::fs::read_dir(dir.path()).unwrap().count(),
            usize::from(existing)
        );
        if existing {
            assert_eq!(std::fs::read(&output).unwrap(), KEPT);
        }
    }
}

#[test]
fn combining_images_into_a_pdf_cleans_up() {
    check_combined(
        |inputs, output, options, on_existing, cancellation, progress| {
            convert_images_to_pdf(inputs, output, options, on_existing, cancellation, progress)
        },
        OutputFormat::Pdf,
    );
}

#[test]
fn combining_images_into_an_icon_cleans_up() {
    check_combined(
        |inputs, output, options, on_existing, cancellation, progress| {
            convert_images_to_icon(inputs, output, options, on_existing, cancellation, progress)
        },
        OutputFormat::Ico,
    );
}

#[test]
fn animated_gif_routes_clean_up() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("in.gif");
    let mut encoder = image::codecs::gif::GifEncoder::new(std::fs::File::create(&path).unwrap());
    for shade in [0u8, 128, 255] {
        let frame = image::RgbaImage::from_pixel(16, 16, image::Rgba([shade, shade, shade, 255]));
        encoder.encode_frame(image::Frame::new(frame)).unwrap();
    }
    drop(encoder);
    check(&path);
}

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |crc, &byte| {
        (0..8).fold(crc ^ u32::from(byte), |crc, _| {
            (crc >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(crc & 1))
        })
    })
}

fn chunk(png: &mut Vec<u8>, kind: &[u8; 4], body: &[u8]) {
    png.extend((body.len() as u32).to_be_bytes());
    let typed = [&kind[..], body].concat();
    png.extend(&typed);
    png.extend(crc32(&typed).to_be_bytes());
}

fn animated_png() -> Vec<u8> {
    let side = 16u32;
    let mut deflate = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    for _ in 0..side {
        deflate.write_all(&[0; 65]).unwrap();
    }
    let pixels = deflate.finish().unwrap();
    let control = |sequence: u32| {
        let mut body = Vec::new();
        for value in [sequence, side, side, 0, 0] {
            body.extend(value.to_be_bytes());
        }
        body.extend([0, 1, 0, 10, 0, 0]);
        body
    };
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = [side.to_be_bytes(), side.to_be_bytes()].concat();
    header.extend([8, 6, 0, 0, 0]);
    chunk(&mut png, b"IHDR", &header);
    chunk(
        &mut png,
        b"acTL",
        &[2u32.to_be_bytes(), 0u32.to_be_bytes()].concat(),
    );
    chunk(&mut png, b"fcTL", &control(0));
    chunk(&mut png, b"IDAT", &pixels);
    chunk(&mut png, b"fcTL", &control(1));
    chunk(
        &mut png,
        b"fdAT",
        &[&2u32.to_be_bytes()[..], &pixels].concat(),
    );
    chunk(&mut png, b"IEND", &[]);
    png
}

#[test]
fn animated_png_routes_clean_up() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("in.png");
    std::fs::write(&path, animated_png()).unwrap();
    check(&path);
}
