#[path = "support/animation_fixtures.rs"]
#[allow(dead_code)]
mod animation_fixtures;

use std::io::Cursor;
use std::path::PathBuf;

use animation_fixtures::png_chunk;
use image::codecs::gif::GifEncoder;
use image::codecs::jpeg::JpegEncoder;
use image::{Delay, Frame, GrayImage, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use iqleb_image::{
    decode_from_path, decode_svg_sized_cancellable, ImageError, SvgSize, MAX_SVG_PICTURES,
    MAX_SVG_PICTURE_HREF_BYTES, MAX_SVG_PICTURE_PIXELS,
};

const NS: &str = r#"xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink""#;
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let group = chunk.iter().enumerate().fold(0u32, |acc, (at, byte)| {
            acc | u32::from(*byte) << (16 - 8 * at)
        });
        for at in 0..4 {
            if at <= chunk.len() {
                text.push(ALPHABET[(group >> (18 - 6 * at) & 63) as usize] as char);
            } else {
                text.push('=');
            }
        }
    }
    text
}

fn uri(mime: &str, bytes: &[u8]) -> String {
    format!("data:{mime};base64,{}", base64(bytes))
}

fn encoded(write: impl FnOnce(&mut Cursor<Vec<u8>>)) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    write(&mut out);
    out.into_inner()
}

fn png_of(width: u32, height: u32, pixel: [u8; 4]) -> Vec<u8> {
    encoded(|out| {
        RgbaImage::from_pixel(width, height, Rgba(pixel))
            .write_to(out, ImageFormat::Png)
            .unwrap()
    })
}

fn jpeg_of(width: u32, height: u32, pixel: [u8; 3]) -> Vec<u8> {
    encoded(|out| {
        JpegEncoder::new_with_quality(out, 95)
            .encode_image(&RgbImage::from_pixel(width, height, Rgb(pixel)))
            .unwrap()
    })
}

fn animated_gif() -> Vec<u8> {
    let frame = |shade: u8| {
        Frame::from_parts(
            RgbaImage::from_pixel(4, 4, Rgba([shade, 0, 0, 255])),
            0,
            0,
            Delay::from_numer_denom_ms(100, 1),
        )
    };
    let mut bytes = Vec::new();
    GifEncoder::new(&mut bytes)
        .encode_frames([frame(10), frame(200)])
        .unwrap();
    bytes
}

fn animated_png() -> Vec<u8> {
    let mut bytes = png_of(4, 4, [0, 0, 0, 255]);
    let at = bytes.windows(4).position(|w| w == b"IDAT").unwrap() - 4;
    let mut control = 8u32.to_be_bytes().to_vec();
    control.extend_from_slice(b"acTL");
    control.extend_from_slice(&[0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0]);
    bytes.splice(at..at, control);
    bytes
}

fn animated_webp() -> Vec<u8> {
    let mut bytes = b"RIFF".to_vec();
    bytes.extend_from_slice(&22u32.to_le_bytes());
    bytes.extend_from_slice(b"WEBPVP8X");
    bytes.extend_from_slice(&10u32.to_le_bytes());
    bytes.extend_from_slice(&[0x02, 0, 0, 0, 3, 0, 0, 3, 0, 0]);
    bytes
}

fn declaring(width: u32, height: u32) -> Vec<u8> {
    let mut png = png_of(1, 1, [0, 0, 0, 255]);
    let header = [
        &width.to_be_bytes()[..],
        &height.to_be_bytes(),
        &png[24..29],
    ]
    .concat();
    png.splice(8..33, png_chunk(b"IHDR", &header));
    png
}

fn page(body: &str) -> String {
    format!(r#"<svg {NS} width="8" height="8">{body}</svg>"#)
}

fn picture(href: &str) -> String {
    page(&format!(
        r#"<image width="8" height="8" xlink:href="{href}"/>"#
    ))
}

fn path_of(svg: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("picture.svg");
    std::fs::write(&path, svg).unwrap();
    (dir, path)
}

fn render(svg: &str) -> (u32, u32, Vec<u8>) {
    let (_dir, path) = path_of(svg);
    decode_from_path(&path).unwrap().to_rgba8()
}

fn reason(svg: &str) -> String {
    let (_dir, path) = path_of(svg);
    match decode_from_path(&path).unwrap_err() {
        ImageError::UnsupportedSvg { reason, .. } => reason,
        other => panic!("expected an unsupported-SVG refusal, got {other}"),
    }
}

fn pixel(image: &(u32, u32, Vec<u8>), x: u32, y: u32) -> [u8; 4] {
    let at = ((y * image.0 + x) * 4) as usize;
    image.2[at..at + 4].try_into().unwrap()
}

#[test]
fn an_embedded_png_is_drawn_where_the_image_element_places_it() {
    let image = render(&picture(&uri("image/png", &png_of(4, 4, [255, 0, 0, 255]))));
    assert_eq!(pixel(&image, 3, 3), [255, 0, 0, 255]);
    assert_eq!(pixel(&image, 7, 7), [255, 0, 0, 255]);
}

#[test]
fn an_embedded_jpeg_is_drawn() {
    let image = render(&picture(&uri("image/jpeg", &jpeg_of(8, 8, [0, 200, 0]))));
    let [red, green, blue, alpha] = pixel(&image, 4, 4);
    assert!(red < 8 && green > 190 && blue < 8 && alpha == 255);
}

#[test]
fn an_embedded_gif_and_webp_are_drawn() {
    let still = encoded(|out| {
        GifEncoder::new(out.get_mut())
            .encode_frame(Frame::new(RgbaImage::from_pixel(
                4,
                4,
                Rgba([0, 0, 255, 255]),
            )))
            .unwrap()
    });
    let gif = render(&picture(&uri("image/gif", &still)));
    assert_eq!(pixel(&gif, 4, 4), [0, 0, 255, 255]);
    let webp = encoded(|out| {
        RgbaImage::from_pixel(4, 4, Rgba([0, 0, 255, 255]))
            .write_to(out, ImageFormat::WebP)
            .unwrap()
    });
    let image = render(&picture(&uri("image/webp", &webp)));
    assert_eq!(pixel(&image, 4, 4), [0, 0, 255, 255]);
}

#[test]
fn transparency_in_an_embedded_picture_is_kept() {
    let image = render(&picture(&uri("image/png", &png_of(4, 4, [255, 0, 0, 0]))));
    assert_eq!(pixel(&image, 4, 4)[3], 0);
}

#[test]
fn a_picture_scales_and_clips_with_its_element() {
    let image = render(&page(&format!(
        r#"<image x="2" y="2" width="4" height="4" xlink:href="{}"/>"#,
        uri("image/png", &png_of(2, 2, [0, 0, 255, 255]))
    )));
    assert_eq!(pixel(&image, 0, 0)[3], 0);
    assert_eq!(pixel(&image, 3, 3), [0, 0, 255, 255]);
}

#[test]
fn pictures_that_are_not_embedded_are_refused() {
    for href in [
        "file:///etc/hostname",
        "/etc/hostname",
        "https://example.com/a.png",
        "relative.png",
        "#other",
        "",
    ] {
        let why = reason(&picture(href));
        assert!(why.contains("not an embedded"), "{href}: {why}");
    }
    let why = reason(&page(&format!(
        r#"<image href="file:///etc/hostname" xlink:href="{}"/>"#,
        uri("image/png", &png_of(1, 1, [0, 0, 0, 255]))
    )));
    assert!(why.contains("not an embedded"), "{why}");
}

#[test]
fn pictures_of_other_kinds_are_refused() {
    let svg = uri("image/svg+xml", page("").as_bytes());
    assert!(reason(&picture(&svg)).contains("not an embedded"));
    let nested = uri("image/svg+xml", picture(&svg).as_bytes());
    assert!(reason(&picture(&nested)).contains("not an embedded"));
    for kind in ["image/bmp", "image/tiff", "text/plain", "image/jpg"] {
        let href = uri(kind, &png_of(1, 1, [0, 0, 0, 255]));
        assert!(
            reason(&picture(&href)).contains("not an embedded"),
            "{kind}"
        );
    }
    let reference = page(r##"<filter id="f"><feImage xlink:href="#r"/></filter>"##);
    assert!(reason(&reference).contains("picture"));
}

#[test]
fn a_payload_that_is_not_base64_is_refused() {
    for payload in ["iVBO!!!!", "iVBO%41AA", "iVBO-_AA"] {
        let svg = picture(&format!("data:image/png;base64,{payload}"));
        assert!(reason(&svg).contains("base64"), "{payload}");
    }
}

#[test]
fn a_payload_that_lies_about_its_type_is_refused_before_decoding() {
    let png = png_of(4, 4, [0, 0, 0, 255]);
    for mime in ["image/jpeg", "image/gif", "image/webp"] {
        assert!(
            reason(&picture(&uri(mime, &png))).contains("says it is"),
            "{mime}"
        );
    }
    assert!(reason(&picture(&uri("image/png", b"not a picture at all"))).contains("says it is"));
}

#[test]
fn a_truncated_payload_is_refused() {
    let png = png_of(64, 64, [9, 9, 9, 255]);
    let why = reason(&picture(&uri("image/png", &png[..png.len() / 2])));
    assert!(why.contains("refused"), "{why}");
    let jpeg = jpeg_of(64, 64, [9, 9, 9]);
    assert!(reason(&picture(&uri("image/jpeg", &jpeg[..jpeg.len() / 2]))).contains("refused"));
}

#[test]
fn a_header_declaring_thirty_thousand_pixels_each_way_is_refused_before_allocation() {
    let why = reason(&picture(&uri("image/png", &declaring(30_000, 30_000))));
    assert!(why.contains("refused") && why.contains("memory"), "{why}");
    let why = reason(&picture(&uri("image/png", &declaring(1_000_000, 1))));
    assert!(why.contains("refused"), "{why}");
}

#[test]
fn pictures_over_the_pixel_budget_are_refused_without_decoding_them() {
    let side = (MAX_SVG_PICTURE_PIXELS as f64).sqrt() as u32 + 100;
    let big = encoded(|out| {
        GrayImage::new(side, side)
            .write_to(out, ImageFormat::Png)
            .unwrap()
    });
    let why = reason(&picture(&uri("image/png", &big)));
    assert!(why.contains("pixels in all"), "{why}");
}

#[test]
fn ten_thousand_tiny_pictures_are_refused_by_count() {
    let tiny = uri("image/png", &png_of(1, 1, [0, 0, 0, 255]));
    let body = format!(r#"<image width="1" height="1" xlink:href="{tiny}"/>"#).repeat(10_000);
    let why = reason(&page(&body));
    assert!(
        why.contains(&format!("more than {MAX_SVG_PICTURES} pictures")),
        "{why}"
    );
    let few =
        format!(r#"<image width="1" height="1" xlink:href="{tiny}"/>"#).repeat(MAX_SVG_PICTURES);
    assert_eq!(render(&page(&few)).0, 8);
}

#[test]
fn the_total_bytes_of_embedded_pictures_are_capped() {
    let filler = "A".repeat(MAX_SVG_PICTURE_HREF_BYTES + 4);
    let why = reason(&picture(&format!("data:image/png;base64,{filler}")));
    assert!(why.contains("of data"), "{why}");
}

#[test]
fn a_picture_a_use_symbol_or_marker_would_repeat_is_refused() {
    let href = uri("image/png", &png_of(1, 1, [0, 0, 0, 255]));
    let image = format!(r#"<image id="p" width="1" height="1" xlink:href="{href}"/>"#);
    let used = page(&format!(
        r##"<defs>{image}</defs>{}"##,
        r##"<use xlink:href="#p"/>"##.repeat(3)
    ));
    assert!(reason(&used).contains("repeats"), "used");
    let wrapped = page(&format!(
        r##"<defs><g id="g">{}</g></defs><use xlink:href="#g"/>"##,
        image.replace(r#" id="p""#, "")
    ));
    assert!(reason(&wrapped).contains("repeats"), "wrapped");
    let symbol = page(&format!(
        r##"<symbol id="s">{}</symbol><use xlink:href="#s"/>"##,
        image.replace(r#" id="p""#, "")
    ));
    assert!(reason(&symbol).contains("repeats"), "symbol");
    let marker = page(&format!(
        r##"<marker id="m" markerWidth="1" markerHeight="1">{}</marker><path d="M0 0L8 8" marker-mid="url(#m)"/>"##,
        image.replace(r#" id="p""#, "")
    ));
    assert!(reason(&marker).contains("repeats"), "marker");
}

#[test]
fn an_unreferenced_picture_with_an_id_is_still_drawn() {
    let href = uri("image/png", &png_of(4, 4, [255, 0, 0, 255]));
    let image = render(&page(&format!(
        r#"<image id="logo" width="8" height="8" xlink:href="{href}"/>"#
    )));
    assert_eq!(pixel(&image, 4, 4), [255, 0, 0, 255]);
}

#[test]
fn animated_pictures_are_refused() {
    for (mime, bytes) in [
        ("image/gif", animated_gif()),
        ("image/png", animated_png()),
        ("image/webp", animated_webp()),
    ] {
        let why = reason(&picture(&uri(mime, &bytes)));
        assert!(why.contains("animated"), "{mime}: {why}");
    }
}

#[test]
fn a_link_to_the_picture_does_not_count_as_repeating_it() {
    let href = uri("image/png", &png_of(4, 4, [255, 0, 0, 255]));
    let image = render(&page(&format!(
        r##"<a href="#p"><image id="p" width="8" height="8" xlink:href="{href}"/></a>"##
    )));
    assert_eq!(pixel(&image, 4, 4), [255, 0, 0, 255]);
}

#[test]
fn a_picture_whose_data_is_exactly_the_byte_cap_is_not_refused_for_size() {
    let head = "data:image/png;base64,";
    let filler = "A".repeat(MAX_SVG_PICTURE_HREF_BYTES - head.len());
    let why = reason(&picture(&format!("{head}{filler}")));
    assert!(!why.contains("of data"), "{why}");
}

#[test]
fn a_gif_that_cannot_be_read_is_refused_as_unreadable_not_animated() {
    let why = reason(&picture(&uri("image/gif", b"GIF89a\x01")));
    assert!(
        why.contains("refused") && !why.contains("animated"),
        "{why}"
    );
}

#[test]
fn an_embedded_picture_is_drawn_at_the_scaled_size() {
    let svg = format!(
        r#"<svg {NS} width="8" height="4"><image x="0" y="0" width="4" height="4" xlink:href="{}"/></svg>"#,
        uri("image/png", &png_of(2, 2, [255, 0, 0, 255]))
    );
    let (_dir, path) = path_of(&svg);
    let image = decode_svg_sized_cancellable(&path, Some(SvgSize::Scale { milli: 2000 }), || false)
        .unwrap();
    assert_eq!((image.width(), image.height()), (16, 8));
    let (_, _, pixels) = image.to_rgba8();
    let at = |x: usize, y: usize| &pixels[(y * 16 + x) * 4..(y * 16 + x) * 4 + 4];
    assert_eq!(at(7, 7), [255, 0, 0, 255]);
    assert_eq!(at(8, 4), [0, 0, 0, 0]);
}
