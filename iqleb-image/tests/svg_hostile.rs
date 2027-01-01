use std::path::{Path, PathBuf};

use iqleb_image::{
    decode_from_path, decode_svg_cancellable, read_header_from_path, svg_picture, ImageAxis,
    ImageError, ImageMemoryDetail, MAX_SVG_BYTES,
};

const NS: &str = r#"xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink""#;

fn write(dir: &Path, text: impl AsRef<[u8]>) -> PathBuf {
    let path = dir.join("hostile.svg");
    std::fs::write(&path, text).unwrap();
    path
}

fn refusal(svg: impl AsRef<[u8]>) -> ImageError {
    let dir = tempfile::tempdir().unwrap();
    decode_from_path(&write(dir.path(), svg)).unwrap_err()
}

fn unsupported_reason(svg: impl AsRef<[u8]>) -> String {
    match refusal(svg) {
        ImageError::UnsupportedSvg { reason, .. } => reason,
        other => panic!("expected an unsupported-SVG refusal, got {other}"),
    }
}

#[test]
fn a_doctype_with_entities_is_refused_before_any_expansion() {
    let laughs = format!(
        r#"<?xml version="1.0"?><!DOCTYPE svg [<!ENTITY a "aaaaaaaaaa"><!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;"><!ENTITY c "&b;&b;&b;&b;&b;&b;&b;&b;&b;&b;">]><svg {NS} width="4" height="4"><desc>&c;&c;&c;&c;&c;</desc></svg>"#
    );
    assert!(unsupported_reason(laughs).contains("DOCTYPE"));
    let public = format!(
        r#"<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd"><svg {NS} width="4" height="4"/>"#
    );
    assert!(unsupported_reason(public).contains("DOCTYPE"));
}

#[test]
fn pictures_are_refused_unless_embedded_as_a_data_uri() {
    for href in [
        "data:image/svg+xml;base64,PHN2Zy8+",
        "file:///etc/hostname",
        "/etc/hostname",
        "https://example.com/a.png",
        "relative.png",
    ] {
        let reason = unsupported_reason(format!(
            r#"<svg {NS} width="4" height="4"><image width="4" height="4" xlink:href="{href}"/></svg>"#
        ));
        assert!(reason.contains("picture"), "{href}: {reason}");
    }
    assert!(unsupported_reason(format!(
        r##"<svg {NS} width="4" height="4"><filter id="f"><feImage xlink:href="#r"/></filter></svg>"##
    ))
    .contains("picture"));
}

#[test]
fn references_outside_the_file_are_refused() {
    for body in [
        r##"<use xlink:href="other.svg#a"/>"##,
        r##"<use href="https://example.com/a.svg#a"/>"##,
        r##"<rect width="4" height="4" fill="url(https://example.com/p.svg#g)"/>"##,
        r##"<rect width="4" height="4" fill="url('file:///tmp/p.svg#g')"/>"##,
        r##"<rect width="4" height="4" style="fill:url(data:image/svg+xml;base64,AAAA)"/>"##,
        r##"<style>@import url("https://example.com/a.css");</style>"##,
        r##"<style>rect{fill:url(https://example.com/p.svg#g)}</style>"##,
        r##"<linearGradient id="g" xlink:href="other.svg#h"/>"##,
    ] {
        let reason = unsupported_reason(format!(r#"<svg {NS} width="4" height="4">{body}</svg>"#));
        assert!(
            reason.contains("outside the file") || reason.contains("@import"),
            "{body}: {reason}"
        );
    }
}

#[test]
fn local_references_and_hyperlinks_are_not_external() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        format!(
            r##"<svg {NS} width="4" height="4"><defs><linearGradient id="g"><stop offset="0" stop-color="red"/></linearGradient></defs><a href="https://example.com"><rect width="4" height="4" fill="url(#g)"/></a></svg>"##
        ),
    );
    assert!(decode_from_path(&path).is_ok());
}

#[test]
fn text_is_refused_rather_than_dropped() {
    for body in [
        "<text>hi</text>",
        "<text><tspan>hi</tspan></text>",
        "<defs><text id=\"t\">x</text></defs>",
    ] {
        let reason = unsupported_reason(format!(r#"<svg {NS} width="4" height="4">{body}</svg>"#));
        assert!(
            reason.contains("SVG text is not supported")
                && reason.contains("outlines")
                && !reason.contains("ship"),
            "{body}: {reason}"
        );
    }
}

#[test]
fn an_svg_with_no_size_is_refused_not_defaulted() {
    for root in [
        format!(r#"<svg {NS}/>"#),
        format!(r#"<svg {NS} width="10"/>"#),
        format!(r#"<svg {NS} width="100%" height="100%"/>"#),
        format!(r#"<svg {NS} viewBox="0 0 0 10"/>"#),
    ] {
        assert!(unsupported_reason(root).contains("no size"));
    }
}

#[test]
fn input_that_is_not_an_svg_document_is_refused() {
    assert!(matches!(
        refusal(b"\xff\xfe<\0s\0v\0g\0>\0".as_slice()),
        ImageError::InvalidSvg { .. }
    ));
    assert!(matches!(
        refusal("<html><body/></html>"),
        ImageError::InvalidSvg { .. }
    ));
    assert!(matches!(
        refusal(format!(r#"<svg {NS} width="4" height="4">"#)),
        ImageError::InvalidSvgParse { .. }
    ));
    assert!(matches!(refusal(""), ImageError::InvalidSvgParse { .. }));
    assert!(matches!(
        refusal(r#"<svg width="4" height="4"/>"#),
        ImageError::InvalidSvg { .. }
    ));
}

#[test]
fn a_file_over_the_byte_limit_is_refused_without_parsing_it() {
    let mut text = format!(r#"<svg {NS} width="4" height="4">"#);
    text.push_str(&" ".repeat(MAX_SVG_BYTES as usize));
    text.push_str("</svg>");
    assert!(unsupported_reason(text).contains("larger than"));
}

#[test]
fn too_many_xml_nodes_are_refused() {
    let mut text = format!(r#"<svg {NS} width="4" height="4">"#);
    text.push_str(&"<g/>".repeat(250_000));
    text.push_str("</svg>");
    assert!(unsupported_reason(text).contains("XML nodes"));
}

#[test]
fn very_deep_nesting_is_refused_without_overflowing_the_stack() {
    let mut text = format!(r#"<svg {NS} width="4" height="4">"#);
    text.push_str(&"<g>".repeat(5_000));
    text.push_str(&"</g>".repeat(5_000));
    text.push_str("</svg>");
    assert!(unsupported_reason(text).contains("1,024 levels"));
}

#[test]
fn nesting_just_inside_the_limit_still_renders() {
    let mut text = format!(r#"<svg {NS} width="4" height="4">"#);
    text.push_str(&"<g>".repeat(1_000));
    text.push_str(r#"<rect width="4" height="4"/>"#);
    text.push_str(&"</g>".repeat(1_000));
    text.push_str("</svg>");
    let dir = tempfile::tempdir().unwrap();
    assert!(decode_from_path(&write(dir.path(), text)).is_ok());
}

#[test]
fn an_enormous_declared_size_is_refused_before_a_pixmap_exists() {
    let wide = refusal(format!(r#"<svg {NS} width="1000000" height="10"/>"#));
    assert!(matches!(
        wide,
        ImageError::AxisTooLarge {
            axis: ImageAxis::Wide,
            ..
        }
    ));
    let tall = refusal(format!(r#"<svg {NS} viewBox="0 0 10 5000000"/>"#));
    assert!(matches!(
        tall,
        ImageError::AxisTooLarge {
            axis: ImageAxis::Tall,
            ..
        }
    ));
    let both = refusal(format!(r#"<svg {NS} width="30000" height="30000"/>"#));
    assert!(matches!(
        both,
        ImageError::NeedsMemory {
            detail: ImageMemoryDetail::HeaderTooBig { .. },
            ..
        }
    ));
}

#[test]
fn the_header_read_refuses_what_the_render_would() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        format!(r#"<svg {NS} width="1000000" height="10"/>"#),
    );
    assert!(matches!(
        read_header_from_path(&path),
        Err(ImageError::AxisTooLarge { .. })
    ));
}

#[test]
fn stacked_transparency_groups_are_charged_before_any_layer_is_allocated() {
    let depth = 400;
    let mut text = format!(r#"<svg {NS} width="8000" height="8000">"#);
    text.push_str(&r#"<g opacity="0.5">"#.repeat(depth));
    text.push_str(r#"<rect width="8000" height="8000"/>"#);
    text.push_str(&"</g>".repeat(depth));
    text.push_str("</svg>");
    match refusal(text) {
        ImageError::NeedsMemory {
            detail: ImageMemoryDetail::SvgLayersTooBig { layers, .. },
            ..
        } => assert!(layers > depth as u64),
        other => panic!("expected a layer-memory refusal, got {other}"),
    }
}

#[test]
fn a_filter_region_larger_than_the_canvas_stays_within_the_canvas() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        format!(
            r##"<svg {NS} width="64" height="64"><filter id="f" x="-1000000" y="-1000000" width="2000000" height="2000000"><feGaussianBlur stdDeviation="1000000"/></filter><rect width="64" height="64" filter="url(#f)"/></svg>"##
        ),
    );
    let image = decode_from_path(&path).unwrap();
    assert_eq!((image.width(), image.height()), (64, 64));
}

#[test]
fn an_exponential_use_expansion_ends_in_a_refusal_not_exhaustion() {
    let mut text =
        format!(r##"<svg {NS} width="64" height="64"><defs><rect id="u0" width="1" height="1"/>"##);
    for level in 1..=40 {
        text.push_str(&format!(
            r##"<g id="u{level}"><use xlink:href="#u{}"/><use xlink:href="#u{}"/></g>"##,
            level - 1,
            level - 1
        ));
    }
    text.push_str(r##"</defs><use xlink:href="#u40"/></svg>"##);
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), text);
    let outcome = decode_from_path(&path);
    match outcome {
        Err(ImageError::UnsupportedSvg { reason, .. }) => {
            assert!(reason.contains("1,000,000 elements"))
        }
        other => panic!("expected an expansion refusal, got {other:?}"),
    }
}

#[test]
fn cancellation_returns_before_a_slow_render_finishes() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        format!(
            r##"<svg {NS} width="2000" height="2000"><filter id="f" x="0" y="0" width="1" height="1"><feMorphology radius="20"/></filter><rect width="2000" height="2000" filter="url(#f)"/></svg>"##
        ),
    );
    let polls = std::sync::atomic::AtomicUsize::new(0);
    let outcome = decode_svg_cancellable(&path, || {
        polls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) >= 3
    });
    assert!(matches!(outcome, Err(ImageError::DecodeCancelled)));
}

#[test]
fn filters_that_would_run_for_minutes_are_refused_before_rendering() {
    for primitive in [
        r#"<feMorphology radius="200"/>"#,
        r#"<feTurbulence baseFrequency="0.01" numOctaves="100000"/>"#,
    ] {
        let reason = unsupported_reason(format!(
            r##"<svg {NS} width="3000" height="3000"><filter id="f" x="0" y="0" width="1" height="1">{primitive}</filter><rect width="3000" height="3000" filter="url(#f)"/></svg>"##
        ));
        assert!(reason.contains("estimated"), "{primitive}: {reason}");
    }
}

#[test]
fn thousands_of_canvas_sized_transparency_groups_are_refused_before_rendering() {
    let mut text = format!(r#"<svg {NS} width="4000" height="4000">"#);
    for _ in 0..60_000 {
        text.push_str(r#"<g opacity="0.5"><rect width="4000" height="4000"/></g>"#);
    }
    text.push_str("</svg>");
    assert!(unsupported_reason(text).contains("estimated"));
}

#[test]
fn a_filter_is_charged_for_its_region_not_for_the_shape_it_filters() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        format!(
            r##"<svg {NS} width="3000" height="3000"><filter id="f" filterUnits="userSpaceOnUse" x="0" y="0" width="3000" height="3000"><feTurbulence baseFrequency="0.01" numOctaves="100000"/></filter><rect width="1" height="1" filter="url(#f)"/></svg>"##
        ),
    );
    match decode_from_path(&path) {
        Err(ImageError::UnsupportedSvg { reason, .. }) => assert!(reason.contains("estimated")),
        other => panic!("expected the drawing-time refusal, got {other:?}"),
    }
}

fn refused_for_drawing_time(svg: String) -> bool {
    let dir = tempfile::tempdir().unwrap();
    match decode_from_path(&write(dir.path(), svg)) {
        Err(ImageError::UnsupportedSvg { reason, .. }) => reason.contains("estimated"),
        Ok(_) => false,
        other => panic!("expected a drawing-time verdict, got {other:?}"),
    }
}

#[test]
fn render_work_is_estimated_as_drawn() {
    for (side, body) in [
        (
            10000,
            r##"<pattern id="p" width="8" height="8" patternUnits="userSpaceOnUse"><rect width="4" height="4"/></pattern><rect width="10" height="10" fill="url(#p)"/>"##,
        ),
        (
            10000,
            r##"<clipPath id="c"><rect width="4" height="4"/></clipPath><pattern id="p" width="8" height="8" patternUnits="userSpaceOnUse"><g clip-path="url(#c)"><rect width="4" height="4"/></g></pattern><rect width="10" height="10" fill="url(#p)"/>"##,
        ),
        (
            4000,
            r##"<pattern id="p" width="8" height="8" patternUnits="userSpaceOnUse"><g opacity="0.5"><rect x="-50000" y="-50000" width="100000" height="100000"/></g></pattern><rect width="10" height="10" fill="url(#p)"/>"##,
        ),
        (
            4000,
            r##"<pattern id="p" width="1" height="1" viewBox="0 0 100000 100000"><g opacity="0.9"><g opacity="0.9"><g opacity="0.9"><rect width="100000" height="100000"/></g></g></g></pattern><rect width="10" height="10" fill="url(#p)"/>"##,
        ),
        (
            1000,
            r##"<filter id="f" filterUnits="userSpaceOnUse" x="-20000" y="-20000" width="10000" height="10000"><feTurbulence baseFrequency="0.01" numOctaves="100"/></filter><rect width="1" height="1" filter="url(#f)"/>"##,
        ),
    ] {
        let svg = format!(r#"<svg {NS} width="{side}" height="{side}">{body}</svg>"#);
        assert!(!refused_for_drawing_time(svg), "{body}");
    }
}

#[test]
fn transparency_groups_clipped_away_entirely_cost_no_drawing_time() {
    let mut text = format!(
        r#"<svg {NS} width="4000" height="4000"><clipPath id="c"><rect x="3000" y="3000" width="1" height="1"/></clipPath>"#
    );
    for _ in 0..1_000 {
        text.push_str(r#"<g opacity="0.5" clip-path="url(#c)"><rect width="1" height="1"/></g>"#);
    }
    text.push_str("</svg>");
    let dir = tempfile::tempdir().unwrap();
    assert!(decode_from_path(&write(dir.path(), text)).is_ok());
}

#[test]
fn modest_filters_still_render() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        format!(
            r##"<svg {NS} width="64" height="64"><filter id="f"><feMorphology radius="2"/><feGaussianBlur stdDeviation="3"/></filter><rect width="32" height="32" filter="url(#f)"/></svg>"##
        ),
    );
    assert!(decode_from_path(&path).is_ok());
}

#[test]
fn a_missing_file_reports_the_read_failure() {
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(
        decode_from_path(&dir.path().join("absent.svg")),
        Err(ImageError::Read { .. })
    ));
}

#[test]
fn an_import_without_a_url_is_still_refused() {
    let reason = unsupported_reason(format!(
        r#"<svg {NS} width="4" height="4"><style>@import "other.css";</style></svg>"#
    ));
    assert!(reason.contains("@import"));
}

fn layers_of(body: &str, filter: &str) -> u64 {
    let text =
        format!(r##"<svg {NS} width="8000" height="8000"><defs>{filter}</defs>{body}</svg>"##);
    match refusal(text) {
        ImageError::NeedsMemory {
            detail: ImageMemoryDetail::SvgLayersTooBig { layers, .. },
            ..
        } => layers,
        other => panic!("expected a layer-memory refusal, got {other}"),
    }
}

#[test]
fn the_layers_held_at_once_are_counted_per_nesting_and_per_filter() {
    let rect = r#"<rect width="8000" height="8000"/>"#;
    let two = format!(r#"<g opacity="0.5"><g opacity="0.5">{rect}</g></g>"#);
    assert_eq!(layers_of(&two, ""), 3);
    let wide_and_deep = format!(
        r#"<g opacity="0.5">{rect}</g><g opacity="0.5"><g opacity="0.5"><g opacity="0.5">{rect}</g></g></g><g opacity="0.5">{rect}</g>"#
    );
    assert_eq!(layers_of(&wide_and_deep, ""), 4);
    let filtered = format!(r##"<g filter="url(#f)">{rect}</g>"##);
    let filter = r#"<filter id="f"><feOffset dx="1"/><feOffset dx="2"/></filter>"#;
    assert_eq!(layers_of(&filtered, filter), 1 + 1 + (2 + 2));
    let masked = format!(r##"<g mask="url(#m)">{rect}</g>"##);
    let mask = format!(r#"<mask id="m"><g opacity="0.5">{rect}</g></mask>"#);
    assert_eq!(layers_of(&masked, &mask), 1 + 1 + 2 + 1);
}

#[test]
fn clip_paths_masks_and_the_largest_filter_are_counted_where_they_nest() {
    let rect = r#"<rect width="8000" height="8000"/>"#;
    let clipped = format!(r##"<g clip-path="url(#c)">{rect}</g>"##);
    let clip = format!(r#"<clipPath id="c">{rect}</clipPath>"#);
    assert_eq!(layers_of(&clipped, &clip), 1 + 1 + 1 + 1);
    let doubly = format!(
        r##"<clipPath id="c" clip-path="url(#d)">{rect}</clipPath><clipPath id="d">{rect}</clipPath>"##
    );
    assert_eq!(layers_of(&clipped, &doubly), 1 + 1 + 2 + 1);
    let masked = format!(r##"<g mask="url(#m)">{rect}</g>"##);
    let nested =
        format!(r##"<mask id="m" mask="url(#n)">{rect}</mask><mask id="n">{rect}</mask>"##);
    assert_eq!(layers_of(&masked, &nested), 1 + 1 + 2 + 1);
    let filtered =
        format!(r##"<g filter="url(#big)">{rect}</g><g filter="url(#small)">{rect}</g>"##);
    let filters = r#"<filter id="small"><feOffset dx="1"/></filter><filter id="big"><feOffset dx="1"/><feOffset dx="2"/><feOffset dx="3"/></filter>"#;
    assert_eq!(layers_of(&filtered, filters), 1 + 1 + (2 + 2));
}

#[test]
fn turbulence_with_negative_octaves_is_charged_for_the_octave_it_renders() {
    let rects = r#"<rect width="3000" height="3000" filter="url(#f)"/>"#.repeat(100);
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        format!(
            r##"<svg {NS} width="3000" height="3000"><filter id="f" x="0" y="0" width="1" height="1"><feTurbulence baseFrequency="0.01" numOctaves="-1"/></filter>{rects}</svg>"##
        ),
    );
    match decode_from_path(&path) {
        Err(ImageError::UnsupportedSvg { reason, .. }) => assert!(reason.contains("estimated")),
        other => panic!("expected the drawing-time refusal, got {other:?}"),
    }
}

#[test]
fn a_convolution_with_a_mismatched_kernel_passes_through_at_no_cost() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        format!(
            r##"<svg {NS} width="64" height="64"><filter id="f"><feConvolveMatrix order="100000" kernelMatrix="1"/></filter><rect width="32" height="32" filter="url(#f)"/></svg>"##
        ),
    );
    assert!(decode_from_path(&path).is_ok());
}

#[test]
fn a_cancelled_call_does_not_report_the_estimate() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        format!(
            r##"<svg {NS} width="3000" height="3000"><filter id="f" x="0" y="0" width="1" height="1"><feTurbulence baseFrequency="0.01" numOctaves="100000"/></filter><rect width="3000" height="3000" filter="url(#f)"/></svg>"##
        ),
    );
    assert!(matches!(
        decode_svg_cancellable(&path, || true),
        Err(ImageError::DecodeCancelled)
    ));
    assert!(matches!(
        svg_picture(&path, &|| true),
        Err(ImageError::DecodeCancelled)
    ));
}
