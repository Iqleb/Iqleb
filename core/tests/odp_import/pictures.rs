use super::support::*;
use iqleb_core::rich_content::{ObjectContent, UnsupportedKind};

fn image_frame(href: &str) -> String {
    format!("<draw:frame svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"4cm\" svg:height=\"2cm\"><draw:image xlink:href=\"{href}\"/><svg:title>Logo</svg:title><svg:desc>A logo</svg:desc></draw:frame>")
}

#[test]
fn package_pictures_are_retained_with_frame_size_and_alt_text() {
    let deck = Odp::slides(&page("A", &image_frame("Pictures/a.png")))
        .with_extra("Pictures/a.png", PNG)
        .read()
        .unwrap();
    let ObjectContent::Picture(image) = &objects(&deck, 0)[0].content else {
        panic!("expected picture")
    };
    assert_eq!(deck.media[&image.media].media_type, "image/png");
    assert_eq!(image.alt_text.as_deref(), Some("Logo"));
    assert_eq!(image.description.as_deref(), Some("A logo"));
    let size = image.size.unwrap();
    assert_eq!((size.width_emu, size.height_emu), (1_440_000, 720_000));
    deck.validate().unwrap();
}

#[test]
fn repeated_pictures_share_one_media_entry() {
    let slide = image_frame("Pictures/a.png") + &image_frame("Pictures/a.png");
    let deck = Odp::slides(&page("A", &slide))
        .with_extra("Pictures/a.png", PNG)
        .read()
        .unwrap();
    assert_eq!(deck.media.len(), 1);
}

#[test]
fn external_and_missing_pictures_become_placeholders_without_fetching() {
    let slide = image_frame("https://example.org/a.png")
        + &image_frame("../outside.png")
        + &image_frame("Pictures/none.png");
    let deck = Odp::slides(&page("A", &slide)).read().unwrap();
    assert!(deck.media.is_empty());
    for object in objects(&deck, 0) {
        assert!(matches!(
            &object.content,
            ObjectContent::Unsupported(unsupported) if unsupported.kind == UnsupportedKind::PictureFormat
        ));
    }
    assert!(constructs(&deck).contains(&"picture-format"));
}

#[test]
fn unsupported_picture_formats_are_typed() {
    let slide = image_frame("Pictures/a.gif") + &image_frame("Pictures/b.emf");
    let deck = Odp::slides(&page("A", &slide))
        .with_extra("Pictures/a.gif", GIF)
        .with_extra("Pictures/b.emf", vec![1u8; 64])
        .read()
        .unwrap();
    let kinds: Vec<_> = objects(&deck, 0)
        .iter()
        .map(|object| match &object.content {
            ObjectContent::Unsupported(unsupported) => unsupported.kind,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        kinds,
        [UnsupportedKind::PictureFormat, UnsupportedKind::Metafile]
    );
}

#[test]
fn oversized_pictures_are_refused_by_the_picture_limit() {
    let mut big = PNG.to_vec();
    big.resize(33 * 1024 * 1024, 0);
    let deck = Odp::slides(&page("A", &image_frame("Pictures/a.png")))
        .with_extra("Pictures/a.png", big)
        .read()
        .unwrap();
    assert!(deck.media.is_empty());
    assert!(matches!(
        objects(&deck, 0)[0].content,
        ObjectContent::Unsupported(_)
    ));
}

#[test]
fn inline_binary_data_in_a_flat_deck_is_decoded() {
    let encoded = {
        use std::fmt::Write;
        let mut text = String::new();
        for chunk in PNG.chunks(3) {
            let mut word = [0u8; 3];
            word[..chunk.len()].copy_from_slice(chunk);
            let value = u32::from(word[0]) << 16 | u32::from(word[1]) << 8 | u32::from(word[2]);
            for shift in [18, 12, 6, 0] {
                let _ = write!(
                    text,
                    "{}",
                    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
                        [(value >> shift & 63) as usize] as char
                );
            }
            for _ in 0..(3 - chunk.len()) {
                text.pop();
                text.push('=');
            }
        }
        text
    };
    let flat = format!(
        "<office:document {NAMESPACES} office:mimetype=\"{MIMETYPE}\"><office:automatic-styles>{LAYOUT}</office:automatic-styles><office:master-styles>{MASTER}</office:master-styles><office:body><office:presentation>{}</office:presentation></office:body></office:document>",
        page("A", &format!("<draw:frame svg:width=\"1cm\" svg:height=\"1cm\"><draw:image><office:binary-data>{encoded}</office:binary-data></draw:image></draw:frame>"))
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("deck.fodp");
    std::fs::write(&path, flat).unwrap();
    let deck = iqleb_core::rich_content::read_odp(&path)
        .unwrap()
        .presentation;
    assert!(matches!(
        objects(&deck, 0)[0].content,
        ObjectContent::Picture(_)
    ));
}

fn clipped_frame(clip: &str) -> (String, String) {
    let style = format!("<style:style style:name=\"gr1\" style:family=\"graphic\"><style:graphic-properties fo:clip=\"{clip}\"/></style:style>");
    let frame = "<draw:frame draw:style-name=\"gr1\" svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"4cm\" svg:height=\"2cm\"><draw:image xlink:href=\"Pictures/a.png\"/></draw:frame>".to_owned();
    (style, frame)
}

fn png_with_density(width: u32, height: u32, per_metre: u32) -> Vec<u8> {
    let mut bytes = PNG[..8].to_vec();
    let chunk = |kind: &[u8], data: &[u8]| {
        let mut out = (data.len() as u32).to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        out.extend_from_slice(&[0; 4]);
        out
    };
    let mut header = width.to_be_bytes().to_vec();
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&[8, 6, 0, 0, 0]);
    bytes.extend(chunk(b"IHDR", &header));
    let mut density = per_metre.to_be_bytes().to_vec();
    density.extend_from_slice(&per_metre.to_be_bytes());
    density.push(1);
    bytes.extend(chunk(b"pHYs", &density));
    bytes.extend(chunk(b"IDAT", &[]));
    bytes.extend(chunk(b"IEND", &[]));
    bytes
}

fn crop_of(clip: &str, png: &[u8]) -> (Option<iqleb_core::rich_content::PictureCrop>, Vec<String>) {
    let (style, frame) = clipped_frame(clip);
    let deck = Odp::new(&style, &page("A", &frame))
        .with_extra("Pictures/a.png", png)
        .read()
        .unwrap();
    deck.validate().unwrap();
    let constructs = constructs(&deck).into_iter().map(str::to_owned).collect();
    (objects(&deck, 0)[0].detail.crop, constructs)
}

#[test]
fn picture_crop_is_relative_to_the_natural_size() {
    let png = png_with_density(378, 189, 3_780);
    let (crop, _) = crop_of("rect(0.5cm, 1cm, 0cm, 2cm)", &png);
    let crop = crop.expect("crop");
    assert_eq!(crop.left_thousandths, 20_000);
    assert_eq!(crop.right_thousandths, 10_000);
    assert_eq!(crop.top_thousandths, 10_000);
    assert_eq!(crop.bottom_thousandths, 0);
}

#[test]
fn picture_crop_defaults_to_96_dpi_without_density() {
    let png = {
        let mut bytes = png_with_density(96, 96, 3_780);
        let at = bytes
            .windows(4)
            .position(|window| window == b"pHYs")
            .unwrap()
            - 4;
        bytes.drain(at..at + 21);
        bytes
    };
    let (crop, _) = crop_of("rect(0cm, 0cm, 0cm, 0.508cm)", &png);
    assert_eq!(crop.expect("crop").left_thousandths, 20_000);
}

#[test]
fn picture_crop_that_leaves_nothing_is_ignored_with_a_note() {
    let png = png_with_density(378, 189, 3_780);
    let (crop, constructs) = crop_of("rect(0cm, 6cm, 0cm, 6cm)", &png);
    assert_eq!(crop, None);
    assert!(constructs.contains(&"picture crop".to_owned()));
}

#[test]
fn picture_crop_ignores_negative_auto_and_malformed_values() {
    let png = png_with_density(378, 189, 3_780);
    assert_eq!(crop_of("rect(-1cm, auto, auto, -2cm)", &png).0, None);
    assert_eq!(crop_of("rect(1cm, 1cm)", &png).0, None);
    assert_eq!(crop_of("inset(1cm)", &png).0, None);
}

#[test]
fn a_picture_with_only_the_start_of_the_png_signature_is_unsupported() {
    let mut bytes = PNG.to_vec();
    bytes[4] = 0x00;
    let deck = Odp::slides(&page("A", &image_frame("Pictures/a.png")))
        .with_extra("Pictures/a.png", bytes)
        .read()
        .unwrap();
    assert!(deck.media.is_empty());
    assert!(constructs(&deck).contains(&"picture-format"));
}

#[test]
fn a_photo_loses_its_place_in_powerpoint() {
    const PLACE: &[u8] = b"MM\0*\0\0\0\x08\0\0\0\0\0\0a camera at 51.5007 N";
    let mut crc = flate2::Crc::new();
    crc.update(b"eXIf");
    crc.update(PLACE);
    let mut plain = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(1, 1, image::Rgba([200, 30, 60, 255]))
        .write_to(&mut plain, image::ImageFormat::Png)
        .unwrap();
    let plain = plain.into_inner();
    let mut photo = plain[..33].to_vec();
    photo.extend((PLACE.len() as u32).to_be_bytes());
    photo.extend(b"eXIf");
    photo.extend(PLACE);
    photo.extend(crc.sum().to_be_bytes());
    photo.extend(&plain[33..]);
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("deck.odp");
    let deck = Odp::slides(&page("A", &image_frame("Pictures/a.png")))
        .with_extra("Pictures/a.png", photo.clone());
    std::fs::write(&input, deck.bytes()).unwrap();
    for (strip, expected) in [(false, &photo), (true, &plain)] {
        let output = directory.path().join(format!("{strip}.pptx"));
        let mut options = iqleb_core::ConvertOptions {
            to: iqleb_core::OutputFormat::Pptx,
            ..Default::default()
        };
        options.image = options.image.with_strip_metadata(strip);
        iqleb_core::convert(&input, &output, &options, |_| {}).unwrap();
        let deck = iqleb_core::rich_content::read_pptx(&output)
            .unwrap()
            .presentation;
        let pictures: Vec<_> = deck.media.values().map(|media| &media.bytes).collect();
        assert_eq!(pictures, [expected]);
    }
}
