use std::path::PathBuf;

use iqleb_image::{decode_from_path, read_header_from_path, ColorType, ImageError, SvgIgnored};

fn svg_file(svg: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("picture.svg");
    std::fs::write(&path, svg).unwrap();
    (dir, path)
}

fn render(svg: &str) -> (u32, u32, Vec<u8>) {
    let (_dir, path) = svg_file(svg);
    decode_from_path(&path).unwrap().to_rgba8()
}

fn pixel(image: &(u32, u32, Vec<u8>), x: u32, y: u32) -> [u8; 4] {
    let at = ((y * image.0 + x) * 4) as usize;
    image.2[at..at + 4].try_into().unwrap()
}

fn size_of(svg: &str) -> (u32, u32) {
    let (_dir, path) = svg_file(svg);
    let header = read_header_from_path(&path).unwrap();
    (header.width, header.height)
}

const NS: &str = r#"xmlns="http://www.w3.org/2000/svg""#;

#[test]
fn a_filled_rectangle_lands_on_the_pixels_it_covers() {
    let image = render(&format!(
        r##"<svg {NS} width="10" height="10"><rect x="0" y="0" width="5" height="10" fill="#ff0000"/></svg>"##
    ));
    assert_eq!((image.0, image.1), (10, 10));
    assert_eq!(pixel(&image, 2, 5), [255, 0, 0, 255]);
    assert_eq!(pixel(&image, 7, 5), [0, 0, 0, 0]);
}

#[test]
fn the_view_box_scales_into_the_declared_size() {
    let image = render(&format!(
        r##"<svg {NS} width="20" height="20" viewBox="0 0 10 10"><rect x="5" y="0" width="5" height="10" fill="#00ff00"/></svg>"##
    ));
    assert_eq!((image.0, image.1), (20, 20));
    assert_eq!(pixel(&image, 5, 10), [0, 0, 0, 0]);
    assert_eq!(pixel(&image, 15, 10), [0, 255, 0, 255]);
}

#[test]
fn the_size_follows_width_and_height_else_the_view_box() {
    assert_eq!(
        size_of(&format!(r#"<svg {NS} width="30" height="12"/>"#)),
        (30, 12)
    );
    assert_eq!(
        size_of(&format!(r#"<svg {NS} viewBox="0 0 64 48"/>"#)),
        (64, 48)
    );
    assert_eq!(
        size_of(&format!(
            r#"<svg {NS} width="100%" height="100%" viewBox="0 0 64 48"/>"#
        )),
        (64, 48)
    );
    assert_eq!(
        size_of(&format!(r#"<svg {NS} width="1in" height="0.5in"/>"#)),
        (96, 48)
    );
    assert_eq!(
        size_of(&format!(r#"<svg {NS} width="10.2" height="3.5"/>"#)),
        (11, 4)
    );
}

#[test]
fn partial_alpha_is_written_straight_not_premultiplied() {
    let image = render(&format!(
        r##"<svg {NS} width="2" height="2"><rect width="2" height="2" fill="#ff0000" fill-opacity="0.5"/></svg>"##
    ));
    let [r, g, b, a] = pixel(&image, 1, 1);
    assert_eq!((g, b), (0, 0));
    assert!((127..=129).contains(&a), "alpha {a}");
    assert!(r >= 254, "red {r}");
}

#[test]
fn a_linear_gradient_runs_between_its_stops() {
    let image = render(&format!(
        r##"<svg {NS} width="100" height="4"><defs><linearGradient id="g" x1="0" x2="1" y1="0" y2="0"><stop offset="0" stop-color="#000000"/><stop offset="1" stop-color="#ffffff"/></linearGradient></defs><rect width="100" height="4" fill="url(#g)"/></svg>"##
    ));
    let left = pixel(&image, 1, 2)[0];
    let middle = pixel(&image, 50, 2)[0];
    let right = pixel(&image, 98, 2)[0];
    assert!(left < 8, "{left}");
    assert!((120..=135).contains(&middle), "{middle}");
    assert!(right > 247, "{right}");
    assert_eq!(pixel(&image, 50, 2)[3], 255);
}

#[test]
fn strokes_and_curves_paint_where_the_path_runs() {
    let image = render(&format!(
        r##"<svg {NS} width="40" height="40"><circle cx="20" cy="20" r="10" fill="none" stroke="#0000ff" stroke-width="4"/></svg>"##
    ));
    assert_eq!(pixel(&image, 20, 20), [0, 0, 0, 0]);
    assert_eq!(pixel(&image, 30, 20), [0, 0, 255, 255]);
    assert_eq!(pixel(&image, 20, 10), [0, 0, 255, 255]);
    assert_eq!(pixel(&image, 2, 2), [0, 0, 0, 0]);
}

#[test]
fn a_path_with_arcs_and_a_fill_rule_renders() {
    let image = render(&format!(
        r##"<svg {NS} width="20" height="20"><path fill="#123456" fill-rule="evenodd" d="M2 2h16v16H2z M6 6v8h8V6z"/></svg>"##
    ));
    assert_eq!(pixel(&image, 3, 3), [0x12, 0x34, 0x56, 255]);
    assert_eq!(pixel(&image, 10, 10), [0, 0, 0, 0]);
}

#[test]
fn rendering_is_byte_identical_every_time() {
    let svg = format!(
        r##"<svg {NS} width="64" height="64"><defs><radialGradient id="g"><stop offset="0" stop-color="#f00"/><stop offset="1" stop-color="#00f" stop-opacity=".3"/></radialGradient><filter id="b"><feGaussianBlur stdDeviation="2"/></filter></defs><g filter="url(#b)"><circle cx="32" cy="32" r="20" fill="url(#g)"/></g></svg>"##
    );
    assert_eq!(render(&svg), render(&svg));
}

#[test]
fn the_picture_declares_ninety_six_dpi_and_rgba() {
    let (_dir, path) = svg_file(&format!(r#"<svg {NS} width="8" height="8"/>"#));
    let image = decode_from_path(&path).unwrap();
    assert_eq!(image.color_type(), ColorType::Rgba8);
    let resolution = image.resolution().unwrap();
    assert_eq!((resolution.x, resolution.y), (96.0, 96.0));
}

#[test]
fn scripts_animation_and_foreign_content_are_dropped_and_reported() {
    let (_dir, path) = svg_file(&format!(
        r##"<svg {NS} width="4" height="4" onload="alert(1)"><script>alert(2)</script><rect width="4" height="4" fill="#ff0000"><animate attributeName="fill" to="#00ff00" dur="1s"/></rect><foreignObject width="4" height="4"><p xmlns="http://www.w3.org/1999/xhtml">hi</p></foreignObject></svg>"##
    ));
    let image = decode_from_path(&path).unwrap();
    assert_eq!(
        image.svg_ignored(),
        [
            SvgIgnored::Script,
            SvgIgnored::Animation,
            SvgIgnored::ForeignObject
        ]
    );
    assert_eq!(&image.to_rgba8().2[..4], [255, 0, 0, 255]);
}

#[test]
fn an_svg_without_extras_reports_nothing_ignored() {
    let (_dir, path) = svg_file(&format!(
        r#"<svg {NS} width="4" height="4"><rect width="4" height="4"/></svg>"#
    ));
    assert!(decode_from_path(&path).unwrap().svg_ignored().is_empty());
}

#[test]
fn a_frame_other_than_the_first_does_not_exist() {
    let (_dir, path) = svg_file(&format!(r#"<svg {NS} width="4" height="4"/>"#));
    assert_eq!(iqleb_image::frame_count(&path).unwrap(), 1);
    assert!(iqleb_image::decode_frame(&path, 0).is_ok());
    assert!(matches!(
        iqleb_image::decode_frame(&path, 1),
        Err(ImageError::FrameOutOfRange { count: 1, .. })
    ));
}

#[test]
fn a_byte_order_mark_and_an_xml_declaration_are_accepted() {
    let image = render(&format!(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg {NS} width=\"2\" height=\"2\"><rect width=\"2\" height=\"2\"/></svg>"
    ));
    assert_eq!(pixel(&image, 0, 0), [0, 0, 0, 255]);
}

#[test]
fn the_header_and_the_inspection_summary_report_one_unrotated_frame() {
    let (_dir, path) = svg_file(&format!(r#"<svg {NS} width="9" height="5"/>"#));
    let header = read_header_from_path(&path).unwrap();
    assert!(!header.reoriented);
    let summary = iqleb_image::inspect_summary(&path, None).unwrap();
    assert_eq!(
        (
            summary.width,
            summary.height,
            summary.frames,
            summary.color_type
        ),
        (9, 5, 1, ColorType::Rgba8)
    );
    assert!(iqleb_image::inspect_summary(&path, Some(0)).is_ok());
    assert!(matches!(
        iqleb_image::inspect_summary(&path, Some(1)),
        Err(ImageError::FrameOutOfRange { count: 1, .. })
    ));
}

#[test]
fn dropped_kinds_are_listed_once_in_a_fixed_order_whatever_the_document_order() {
    let (_dir, path) = svg_file(&format!(
        r#"<svg {NS} width="4" height="4"><animate attributeName="x"/><set attributeName="y"/><foreignObject/><script/><rect width="4" height="4" onclick="x()" onmouseover="y()"/></svg>"#
    ));
    assert_eq!(
        decode_from_path(&path).unwrap().svg_ignored(),
        [
            SvgIgnored::Script,
            SvgIgnored::Animation,
            SvgIgnored::ForeignObject
        ]
    );
}

#[test]
fn an_event_handler_alone_is_reported_and_an_attribute_named_on_is_not() {
    let (_dir, path) = svg_file(&format!(
        r#"<svg {NS} width="4" height="4"><rect width="4" height="4" onclick="x()"/></svg>"#
    ));
    assert_eq!(
        decode_from_path(&path).unwrap().svg_ignored(),
        [SvgIgnored::Script]
    );
    let (_dir, path) = svg_file(&format!(
        r#"<svg {NS} width="4" height="4"><rect width="4" height="4" on="x"/></svg>"#
    ));
    assert!(decode_from_path(&path).unwrap().svg_ignored().is_empty());
}

#[test]
fn elements_from_other_namespaces_are_not_judged_as_svg() {
    let (_dir, path) = svg_file(&format!(
        r#"<svg {NS} xmlns:x="urn:example" width="4" height="4"><x:text>a</x:text><x:image href="https://example.com/a.png"/><rect width="4" height="4"/></svg>"#
    ));
    assert!(decode_from_path(&path).is_ok());
}

#[test]
fn the_cancellable_entry_point_reads_other_pictures_as_usual() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pixel.png");
    image::RgbaImage::new(2, 3).save(&path).unwrap();
    let image = iqleb_image::decode_svg_cancellable(&path, || true).unwrap();
    assert_eq!((image.width(), image.height()), (2, 3));
}

#[test]
fn a_file_of_exactly_the_byte_limit_is_read() {
    let head = format!(r#"<svg {NS} width="2" height="2">"#);
    let tail = "</svg>";
    let padding = iqleb_image::MAX_SVG_BYTES as usize - head.len() - tail.len();
    let (_dir, path) = svg_file(&format!("{head}{}{tail}", " ".repeat(padding)));
    assert_eq!(
        std::fs::metadata(&path).unwrap().len(),
        iqleb_image::MAX_SVG_BYTES
    );
    assert!(decode_from_path(&path).is_ok());
}

#[test]
fn a_three_letter_handler_name_is_still_a_handler() {
    let (_dir, path) = svg_file(&format!(
        r#"<svg {NS} width="4" height="4"><rect width="4" height="4" onx="x()"/></svg>"#
    ));
    assert_eq!(
        decode_from_path(&path).unwrap().svg_ignored(),
        [SvgIgnored::Script]
    );
}
