use std::io::Read;
use std::path::PathBuf;

use flate2::read::ZlibDecoder;
use iqleb_image::{
    svg_picture, ImageError, PictureReason, RasterKind, SvgPicture, VectorObject, VectorPicture,
    MAX_RASTERISED_PARTS, MAX_VECTOR_OBJECTS,
};

const NS: &str = r#"xmlns="http://www.w3.org/2000/svg""#;

fn file(dir: &tempfile::TempDir, svg: &str) -> PathBuf {
    let path = dir.path().join("drawing.svg");
    std::fs::write(&path, svg).unwrap();
    path
}

fn outcome(svg: &str) -> SvgPicture {
    let dir = tempfile::tempdir().unwrap();
    svg_picture(&file(&dir, svg), &|| false).unwrap()
}

fn vector(svg: &str) -> VectorPicture {
    match outcome(svg) {
        SvgPicture::Vector(picture) => picture,
        SvgPicture::Raster { reason, .. } => panic!("drawn as one picture: {reason:?}"),
    }
}

fn svg(body: &str) -> String {
    format!(r#"<svg {NS} width="40" height="30">{body}</svg>"#)
}

fn inflate(object: &VectorObject) -> String {
    let mut text = String::new();
    ZlibDecoder::new(object.data.as_deref().unwrap())
        .read_to_string(&mut text)
        .unwrap();
    text
}

fn content(picture: &VectorPicture) -> String {
    inflate(&picture.objects[picture.form])
}

fn dictionaries(picture: &VectorPicture) -> String {
    picture
        .objects
        .iter()
        .map(|object| object.dictionary.clone())
        .collect::<Vec<_>>()
        .join("\n")
}

fn kinds(picture: &VectorPicture) -> Vec<RasterKind> {
    picture.rasterised.clone()
}

#[test]
fn a_filled_rectangle_is_one_filled_path_in_a_form_that_flips_to_pdf_space() {
    let picture = vector(&svg(r##"<rect width="4" height="3" fill="#336699"/>"##));
    let page = content(&picture);
    assert!(page.contains("0.2 0.4 0.6 rg"), "{page}");
    assert!(
        page.contains("0 0 m") && page.contains("4 0 l") && page.contains("h\nf\n"),
        "{page}"
    );
    assert_eq!((picture.width, picture.height, picture.shapes), (40, 30, 1));
    assert!(picture.rasterised.is_empty() && picture.is_vector());
    let form = &picture.objects[picture.form].dictionary;
    assert!(
        form.contains("/BBox [0 0 40 30]") && form.contains("/Matrix [1 0 0 -1 0 30]"),
        "{form}"
    );
    assert!(!dictionaries(&picture).contains("/Subtype /Image"));
}

#[test]
fn strokes_keep_their_width_caps_joins_miter_limit_and_dashes() {
    let picture = vector(&svg(
        r##"<path d="M2 2 L20 2 L20 20" fill="none" stroke="#ff0000" stroke-width="2" stroke-linecap="round" stroke-linejoin="bevel" stroke-miterlimit="5" stroke-dasharray="3 1" stroke-dashoffset="2"/>"##,
    ));
    let page = content(&picture);
    assert!(page.contains("1 0 0 RG"), "{page}");
    assert!(page.contains("2 w 1 J 2 j 5 M"), "{page}");
    assert!(page.contains("[3 1] 2 d"), "{page}");
    assert!(page.contains("S\n") && !page.contains("\nf\n"), "{page}");
}

#[test]
fn fill_and_stroke_share_one_operator_and_the_fill_rule_follows_the_file() {
    let both = content(&vector(&svg(
        r##"<rect width="10" height="10" fill="#00f" stroke="#000" stroke-width="1"/>"##,
    )));
    assert!(both.contains("B\n"), "{both}");
    let odd = content(&vector(&svg(
        r##"<path d="M0 0H10V10H0Z M2 2H8V8H2Z" fill="#000" fill-rule="evenodd"/>"##,
    )));
    assert!(odd.contains("f*\n"), "{odd}");
    let first = content(&vector(&svg(
        r##"<rect width="10" height="10" fill="#00f" stroke="#000" paint-order="stroke"/>"##,
    )));
    assert!(
        first.find("S\n").unwrap() < first.rfind("f\n").unwrap(),
        "{first}"
    );
}

#[test]
fn fill_and_stroke_opacity_become_graphics_states() {
    let picture = vector(&svg(
        r##"<rect width="10" height="10" fill="#00f" fill-opacity="0.25" stroke="#000" stroke-opacity="0.5"/>"##,
    ));
    let form = &picture.objects[picture.form].dictionary;
    assert!(
        form.contains("<< /ca 0.25 >>") && form.contains("<< /CA 0.5 >>"),
        "{form}"
    );
}

#[test]
fn group_opacity_is_one_transparency_group_drawn_through_a_graphics_state() {
    let picture = vector(&svg(
        r##"<g opacity="0.5"><rect width="10" height="10" fill="#f00"/><rect x="5" y="5" width="10" height="10" fill="#00f"/></g>"##,
    ));
    let text = dictionaries(&picture);
    assert!(
        text.contains("/Group << /S /Transparency /I true /CS /DeviceRGB >>"),
        "{text}"
    );
    assert!(text.contains("/ca 0.5 /CA 0.5 /BM /Normal"), "{text}");
    assert!(content(&picture).contains(" Do\n"));
    assert_eq!(picture.shapes, 2);
}

#[test]
fn a_blend_mode_is_applied_by_the_group_that_holds_it() {
    let picture = vector(&svg(
        r##"<rect width="20" height="20" fill="#fa0"/><rect width="20" height="20" fill="#08f" style="mix-blend-mode:multiply"/>"##,
    ));
    assert!(dictionaries(&picture).contains("/BM /Multiply"));
    assert!(picture.rasterised.is_empty());
}

#[test]
fn a_blend_mode_pdf_has_no_name_for_draws_the_whole_file_as_one_picture() {
    match outcome(&svg(
        r##"<rect width="20" height="20" fill="#fa0"/><rect width="20" height="20" fill="#08f" style="mix-blend-mode:plus-lighter"/>"##,
    )) {
        SvgPicture::Raster { image, reason } => {
            assert_eq!(reason, PictureReason::BlendMode);
            assert_eq!((image.width(), image.height()), (40, 30));
        }
        SvgPicture::Vector(_) => panic!("plus-lighter has no PDF blend mode"),
    }
    assert!(matches!(
        outcome(&svg(
            r##"<filter id="f"><feGaussianBlur stdDeviation="1"/></filter><rect width="20" height="20" fill="#08f" filter="url(#f)" style="mix-blend-mode:multiply"/>"##
        )),
        SvgPicture::Raster {
            reason: PictureReason::BlendMode,
            ..
        }
    ));
}

#[test]
fn a_shape_with_no_area_that_needs_a_picture_draws_the_whole_file_as_one_picture() {
    assert!(matches!(
        outcome(&svg(
            r##"<pattern id="p" width="4" height="4" patternUnits="userSpaceOnUse"><rect width="2" height="2"/></pattern><path d="M5 5 L35 5" fill="url(#p)"/>"##
        )),
        SvgPicture::Raster {
            reason: PictureReason::TooComplex,
            ..
        }
    ));
}

#[test]
fn a_clip_of_one_shape_is_a_clipping_path_and_keeps_its_rule() {
    let picture = vector(&svg(
        r##"<clipPath id="c"><circle cx="20" cy="15" r="10"/></clipPath><rect width="40" height="30" fill="#d6336c" clip-path="url(#c)"/>"##,
    ));
    assert!(content(&picture).contains("W n\n"));
    assert!(picture.rasterised.is_empty());
    let odd = vector(&svg(
        r##"<clipPath id="c"><path clip-rule="evenodd" d="M0 0H40V30H0Z M10 10H20V20H10Z"/></clipPath><rect width="40" height="30" clip-path="url(#c)"/>"##,
    ));
    assert!(content(&odd).contains("W* n\n"));
    let nested = vector(&svg(
        r##"<clipPath id="a"><rect width="30" height="30"/></clipPath><clipPath id="b" clip-path="url(#a)"><circle cx="20" cy="15" r="12"/></clipPath><rect width="40" height="30" clip-path="url(#b)"/>"##,
    ));
    assert_eq!(content(&nested).matches("W n\n").count(), 2);
}

#[test]
fn an_empty_clip_hides_the_group_it_clips() {
    let picture = vector(&svg(
        r##"<clipPath id="c"/><rect width="40" height="30" fill="#f00" clip-path="url(#c)"/><rect width="2" height="2"/>"##,
    ));
    assert_eq!(picture.shapes, 1);
    assert!(!content(&picture).contains("1 0 0 rg"));
}

#[test]
fn linear_and_radial_gradients_are_shading_patterns_with_stitched_stops() {
    let picture = vector(&svg(
        r##"<linearGradient id="l" x1="0" x2="1"><stop offset="0" stop-color="#f00"/><stop offset=".5" stop-color="#0f0"/><stop offset="1" stop-color="#00f"/></linearGradient>
<radialGradient id="r"><stop offset="0" stop-color="#fff"/><stop offset="1" stop-color="#000"/></radialGradient>
<rect width="20" height="30" fill="url(#l)"/><rect x="20" width="20" height="30" fill="url(#r)"/>"##,
    ));
    let text = dictionaries(&picture);
    assert!(
        text.contains("/ShadingType 2") && text.contains("/ShadingType 3"),
        "{text}"
    );
    assert!(
        text.contains("/FunctionType 3") && text.contains("/FunctionType 2"),
        "{text}"
    );
    assert!(
        text.contains("/Extend [true true]") && text.contains("/PatternType 2"),
        "{text}"
    );
    let page = content(&picture);
    assert!(
        page.contains("/Pattern cs") && page.contains(" scn"),
        "{page}"
    );
    assert!(picture.rasterised.is_empty());
}

#[test]
fn a_gradient_used_twice_is_written_once_and_a_hard_stop_stays_hard() {
    let picture = vector(&svg(
        r##"<linearGradient id="l" gradientUnits="userSpaceOnUse" x1="0" x2="40"><stop offset="0" stop-color="#f00"/><stop offset=".5" stop-color="#f00"/><stop offset=".5" stop-color="#00f"/><stop offset="1" stop-color="#00f"/></linearGradient>
<rect width="40" height="10" fill="url(#l)"/><rect y="10" width="40" height="10" fill="url(#l)"/>"##,
    ));
    let text = dictionaries(&picture);
    assert_eq!(text.matches("/ShadingType 2").count(), 1, "{text}");
    assert_eq!(text.matches("/PatternType 2").count(), 1, "{text}");
    let bounds: f64 = text
        .split("/Bounds [")
        .nth(1)
        .unwrap()
        .split(']')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert!((bounds - 0.5).abs() < 1e-6, "{text}");
}

#[test]
fn gradient_matrices_are_in_the_space_of_the_form_not_the_page() {
    let picture = vector(&svg(
        r##"<linearGradient id="l" gradientUnits="userSpaceOnUse" x1="0" x2="10"><stop offset="0" stop-color="#f00"/><stop offset="1" stop-color="#00f"/></linearGradient>
<g transform="translate(5 7)"><rect width="10" height="10" fill="url(#l)"/></g>"##,
    ));
    assert!(dictionaries(&picture).contains("/Matrix [1 0 0 1 5 7]"));
}

#[test]
fn what_pdf_cannot_draw_exactly_becomes_a_picture_in_place_and_the_rest_stays_vector() {
    let cases: [(&str, RasterKind); 8] = [
        (
            r##"<filter id="f"><feGaussianBlur stdDeviation="2"/></filter><rect x="5" y="5" width="20" height="20" filter="url(#f)"/>"##,
            RasterKind::Filter,
        ),
        (
            r##"<mask id="m"><rect width="40" height="30" fill="#fff"/></mask><rect width="40" height="30" mask="url(#m)"/>"##,
            RasterKind::Mask,
        ),
        (
            r##"<pattern id="p" width="4" height="4" patternUnits="userSpaceOnUse"><rect width="2" height="2"/></pattern><rect width="40" height="30" fill="url(#p)"/>"##,
            RasterKind::Pattern,
        ),
        (
            r##"<linearGradient id="g" x2="0.2" spreadMethod="reflect"><stop offset="0" stop-color="#f00"/><stop offset="1" stop-color="#00f"/></linearGradient><rect width="40" height="30" fill="url(#g)"/>"##,
            RasterKind::Gradient,
        ),
        (
            r##"<linearGradient id="g"><stop offset="0" stop-color="#f00" stop-opacity="0.5"/><stop offset="1" stop-color="#00f"/></linearGradient><rect width="40" height="30" fill="url(#g)"/>"##,
            RasterKind::Gradient,
        ),
        (
            r##"<clipPath id="c"><rect width="10" height="30"/><rect x="20" width="10" height="30"/></clipPath><rect width="40" height="30" clip-path="url(#c)"/>"##,
            RasterKind::Clip,
        ),
        (
            r##"<path d="M5 5 L35 5 L5 25" fill="none" stroke="#000" stroke-width="3" stroke-linejoin="miter-clip"/>"##,
            RasterKind::Join,
        ),
        (
            r##"<path d="M0 0 L1020000 0 L0 4 Z" fill="#000"/>"##,
            RasterKind::Range,
        ),
    ];
    for (body, kind) in cases {
        let picture = vector(&svg(&format!(
            r##"{body}<rect x="30" y="20" width="4" height="4" fill="#0a0"/>"##
        )));
        assert_eq!(kinds(&picture), [kind], "{body}");
        assert_eq!(picture.shapes, 1, "{body}");
        assert!(dictionaries(&picture).contains("/Subtype /Image"), "{body}");
        assert!(content(&picture).contains(" Do\n"), "{body}");
    }
}

#[test]
fn a_picture_in_place_covers_only_the_canvas_at_twice_the_resolution() {
    let picture = vector(&svg(
        r##"<filter id="f" x="-1" y="-1" width="3" height="3"><feGaussianBlur stdDeviation="3"/></filter><rect x="10" y="5" width="20" height="20" fill="#00f" filter="url(#f)"/>"##,
    ));
    let text = dictionaries(&picture);
    assert!(text.contains("/Width 80 /Height 60"), "{text}");
    assert!(
        text.contains("/SMask") && text.contains("/Interpolate true"),
        "{text}"
    );
    assert_eq!(picture.shapes, 0);
    assert!(!picture.is_vector());
}

#[test]
fn a_shape_placed_as_a_picture_keeps_the_outer_half_of_its_stroke() {
    let picture = vector(&svg(
        r##"<pattern id="p" width="4" height="4" patternUnits="userSpaceOnUse"><rect width="2" height="2"/></pattern><rect x="10" y="10" width="20" height="10" fill="url(#p)" stroke="#000" stroke-width="2"/>"##,
    ));
    assert_eq!(kinds(&picture), [RasterKind::Pattern]);
    assert!(
        dictionaries(&picture).contains("/Width 44 /Height 24"),
        "{}",
        dictionaries(&picture)
    );
}

#[test]
fn a_filter_inside_a_transformed_group_lands_where_the_vector_drawing_would() {
    let picture = vector(&svg(
        r##"<filter id="f"><feOffset dx="0"/></filter><g transform="translate(10 6) scale(2)"><rect width="5" height="5" fill="#f00" filter="url(#f)"/></g>"##,
    ));
    assert!(
        content(&picture).contains("q\n2 0 0 2 10 6 cm\nq\n6 0 0 -6 -0.5 5.5 cm\n/X0 Do\nQ\nQ"),
        "{}",
        content(&picture)
    );
    assert_eq!(kinds(&picture), [RasterKind::Filter]);
}

#[test]
fn a_file_with_too_many_pictures_in_place_is_drawn_as_one_picture() {
    let rects =
        r##"<rect width="1" height="1" filter="url(#f)"/>"##.repeat(MAX_RASTERISED_PARTS + 1);
    let outcome = outcome(&svg(&format!(
        r##"<filter id="f"><feOffset dx="0"/></filter>{rects}"##
    )));
    assert!(matches!(
        outcome,
        SvgPicture::Raster {
            reason: PictureReason::TooComplex,
            ..
        }
    ));
}

#[test]
fn a_file_that_needs_more_objects_than_the_ceiling_is_drawn_as_one_picture() {
    let groups =
        r#"<g opacity="0.5"><rect width="1" height="1"/></g>"#.repeat(MAX_VECTOR_OBJECTS + 1);
    assert!(matches!(
        outcome(&svg(&groups)),
        SvgPicture::Raster {
            reason: PictureReason::TooComplex,
            ..
        }
    ));
}

#[test]
fn a_drawing_whose_content_passes_the_byte_ceiling_is_drawn_as_one_picture() {
    let segments: String = (0..120_000)
        .map(|index| {
            format!(
                "L{}.123456 {}.654321 ",
                (index * 13) % 99_999,
                (index * 7) % 99_999
            )
        })
        .collect();
    let uses = r##"<use href="#p"/>"##.repeat(24);
    let outcome = outcome(&svg(&format!(
        r##"<defs><path id="p" d="M0 0 {segments}" fill="none" stroke="#000" stroke-width="0.1"/></defs>{uses}"##
    )));
    assert!(matches!(
        outcome,
        SvgPicture::Raster {
            reason: PictureReason::TooComplex,
            ..
        }
    ));
}

#[test]
fn deeply_nested_transparency_groups_are_drawn_without_overflowing_the_stack() {
    let depth = 900;
    let open = r#"<g opacity="0.99">"#.repeat(depth);
    let close = "</g>".repeat(depth);
    let picture = vector(&svg(&format!(
        r##"{open}<rect width="4" height="4"/>{close}"##
    )));
    assert!(picture.objects.len() > depth);
    assert_eq!(picture.shapes, 1);
}

#[test]
fn the_same_file_gives_the_same_objects_every_time() {
    let body = svg(
        r##"<linearGradient id="l"><stop offset="0" stop-color="#f00"/><stop offset="1" stop-color="#00f"/></linearGradient><g opacity=".5"><rect width="20" height="20" fill="url(#l)"/></g><filter id="f"><feGaussianBlur stdDeviation="2"/></filter><rect x="20" width="10" height="10" filter="url(#f)"/>"##,
    );
    let (first, second) = (vector(&body), vector(&body));
    assert_eq!(first.objects.len(), second.objects.len());
    for (a, b) in first.objects.iter().zip(&second.objects) {
        assert_eq!((&a.dictionary, &a.data), (&b.dictionary, &b.data));
    }
}

#[test]
fn cancelling_stops_before_and_while_the_drawing_is_built() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(&dir, &svg(r#"<rect width="4" height="4"/>"#));
    assert!(matches!(
        svg_picture(&path, &|| true),
        Err(ImageError::DecodeCancelled)
    ));
    let many = file(&dir, &svg(&r#"<rect width="4" height="4"/>"#.repeat(10)));
    let calls = std::sync::atomic::AtomicUsize::new(0);
    let later = || calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) >= 4;
    assert!(matches!(
        svg_picture(&many, &later),
        Err(ImageError::DecodeCancelled)
    ));
}

#[test]
fn the_limits_that_refuse_a_file_for_png_refuse_it_for_the_vector_route_too() {
    let dir = tempfile::tempdir().unwrap();
    for body in [
        r#"<text x="1" y="9">hi</text>"#,
        r#"<image width="4" height="4" href="data:image/png;base64,iVBORw0KGgo="/>"#,
        r#"<rect width="4" height="4" fill="url(https://example.com/x)"/>"#,
    ] {
        let error = svg_picture(&file(&dir, &svg(body)), &|| false).unwrap_err();
        assert!(
            matches!(error, ImageError::UnsupportedSvg { .. }),
            "{body}: {error}"
        );
    }
    let doctype = format!(r#"<!DOCTYPE svg [<!ENTITY a "aaaa">]><svg {NS} width="4" height="4"/>"#);
    assert!(matches!(
        svg_picture(&file(&dir, &doctype), &|| false),
        Err(ImageError::UnsupportedSvg { .. })
    ));
    let no_size = format!(r#"<svg {NS}><rect width="4" height="4"/></svg>"#);
    assert!(svg_picture(&file(&dir, &no_size), &|| false).is_err());
    let slow = format!(
        r##"<svg {NS} width="3000" height="3000"><filter id="f" x="0" y="0" width="1" height="1"><feMorphology radius="200"/></filter><rect width="3000" height="3000" filter="url(#f)"/></svg>"##
    );
    assert!(svg_picture(&file(&dir, &slow), &|| false).is_err());
}

#[test]
fn scripts_and_animation_are_reported_with_the_vector_picture() {
    let picture = vector(&svg(r#"<script>x()</script><rect width="4" height="4"/>"#));
    assert_eq!(picture.ignored.len(), 1);
}

#[test]
fn a_rotated_group_composes_its_matrices_with_its_parent_in_gradient_space() {
    let gradient = r##"<linearGradient id="l" gradientUnits="userSpaceOnUse" x1="0" x2="10"><stop offset="0" stop-color="#f00"/><stop offset="1" stop-color="#00f"/></linearGradient>"##;
    let rotated = vector(&svg(&format!(
        r##"{gradient}<g transform="matrix(0 1 -1 0 10 0)"><rect width="10" height="10" fill="url(#l)"/></g>"##
    )));
    assert!(dictionaries(&rotated).contains("/Matrix [0 1 -1 0 10 0]"));
    let nested = vector(&svg(&format!(
        r##"{gradient}<g transform="matrix(0 1 -1 0 0 0)"><g transform="translate(2 3)"><rect width="10" height="10" fill="url(#l)"/></g></g>"##
    )));
    assert!(
        dictionaries(&nested).contains("/Matrix [0 1 -1 0 -3 2]"),
        "{}",
        dictionaries(&nested)
    );
}

#[test]
fn a_picture_in_place_inside_a_rotated_group_is_placed_through_the_inverse_matrix() {
    let picture = vector(&svg(
        r##"<filter id="f"><feOffset dx="0"/></filter><g transform="matrix(0 2 -2 0 10 0)"><rect width="5" height="5" filter="url(#f)"/></g>"##,
    ));
    assert!(
        content(&picture).contains("0 2 -2 0 10 0 cm\nq\n0 -5.5 -5.5 0 5.5 5 cm\n/X0 Do"),
        "{}",
        content(&picture)
    );
}

#[test]
fn a_group_scaled_to_nothing_is_not_drawn() {
    let picture = vector(&svg(
        r#"<g opacity="0.5" transform="scale(0.0000001)"><rect width="1" height="1"/></g>"#,
    ));
    assert_eq!(picture.shapes, 0);
}

#[test]
fn a_quadratic_curve_is_written_as_the_cubic_that_traces_it() {
    let page = content(&vector(&svg(
        r##"<path d="M0 0 Q10 0 10 10" fill="none" stroke="#000"/>"##,
    )));
    assert!(page.contains("6.666667 0 10 3.333333 10 10 c"), "{page}");
}

#[test]
fn coordinates_are_native_up_to_a_million_user_units_and_pictures_beyond() {
    let at = |edge: u32| {
        vector(&svg(&format!(
            r##"<path d="M0 0 L{edge} 0 L0 4 Z" fill="#000"/>"##
        )))
    };
    assert!(at(1_000_000).rasterised.is_empty());
    assert_eq!(kinds(&at(1_000_001)), [RasterKind::Range]);
}

#[test]
fn a_hidden_shape_in_a_clip_does_not_count_and_a_clip_with_a_group_is_a_picture() {
    let hidden = vector(&svg(
        r##"<clipPath id="c"><rect width="10" height="30" visibility="hidden"/><rect width="20" height="30"/></clipPath><rect width="40" height="30" clip-path="url(#c)"/>"##,
    ));
    assert!(hidden.rasterised.is_empty());
    assert!(content(&hidden).contains("W n\n"));
    let grouped = vector(&svg(
        r##"<clipPath id="d"><circle cx="10" cy="10" r="8"/></clipPath><clipPath id="c"><rect width="20" height="30" clip-path="url(#d)"/></clipPath><rect width="40" height="30" clip-path="url(#c)"/>"##,
    ));
    assert_eq!(kinds(&grouped), [RasterKind::Clip]);
}

#[test]
fn the_object_ceiling_is_exact() {
    let groups = |count: usize| {
        outcome(&svg(
            &r#"<g opacity="0.5"><rect width="1" height="1"/></g>"#.repeat(count),
        ))
    };
    assert!(matches!(
        groups(MAX_VECTOR_OBJECTS - 1),
        SvgPicture::Vector(_)
    ));
    assert!(matches!(
        groups(MAX_VECTOR_OBJECTS),
        SvgPicture::Raster { .. }
    ));
}

#[test]
fn references_between_objects_resolve_to_the_numbers_the_writer_gives() {
    let picture = vector(&svg(
        r##"<filter id="f"><feGaussianBlur stdDeviation="2"/></filter><rect x="5" y="5" width="20" height="20" filter="url(#f)"/>"##,
    ));
    let image = picture
        .objects
        .iter()
        .find(|object| object.dictionary.contains("/SMask"))
        .unwrap();
    assert!(image
        .dictionary_with(|index| format!("{} 0 R", index + 100))
        .contains("/SMask 100 0 R"));
    assert!(vector(&svg("")).is_vector());
}

#[test]
fn two_quarter_turns_make_a_half_turn_and_a_quadratic_from_a_corner_keeps_its_offset() {
    let turned = vector(&svg(
        r##"<linearGradient id="l" gradientUnits="userSpaceOnUse" x2="10"><stop offset="0" stop-color="#f00"/><stop offset="1" stop-color="#00f"/></linearGradient><g transform="matrix(0 1 -1 0 0 0)"><g transform="matrix(0 1 -1 0 0 0)"><rect width="10" height="10" fill="url(#l)"/></g></g>"##,
    ));
    assert!(
        dictionaries(&turned).contains("/Matrix [-1 0 0 -1 0 0]"),
        "{}",
        dictionaries(&turned)
    );
    let page = content(&vector(&svg(
        r##"<path d="M2 2 Q12 2 12 12" fill="none" stroke="#000"/>"##,
    )));
    assert!(page.contains("8.666666 2 12 5.333333 12 12 c"), "{page}");
}

#[test]
fn a_clip_whose_only_shape_is_hidden_hides_what_it_clips() {
    let picture = vector(&svg(
        r##"<clipPath id="c"><rect width="40" height="30" visibility="hidden"/></clipPath><rect width="40" height="30" fill="#f00" clip-path="url(#c)"/><rect width="2" height="2"/>"##,
    ));
    assert_eq!(picture.shapes, 1);
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn png_uri(width: u32, height: u32) -> String {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(width, height, image::Rgba([10, 120, 200, 255]))
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    let mut text = String::from("data:image/png;base64,");
    for chunk in bytes.into_inner().chunks(3) {
        let group = chunk.iter().enumerate().fold(0u32, |acc, (at, byte)| {
            acc | u32::from(*byte) << (16 - 8 * at)
        });
        for at in 0..4 {
            text.push(if at <= chunk.len() {
                ALPHABET[(group >> (18 - 6 * at) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
    text
}

#[test]
fn an_embedded_picture_is_placed_in_place_by_the_vector_route_and_its_limits_still_hold() {
    let picture = vector(&svg(&format!(
        r##"<rect width="40" height="30" fill="#f00"/><image x="10" y="5" width="20" height="10" href="{}"/>"##,
        png_uri(8, 4)
    )));
    assert_eq!(kinds(&picture), [RasterKind::Picture]);
    assert_eq!(picture.shapes, 1);
    assert!(dictionaries(&picture).contains("/Subtype /Image"));
    let dir = tempfile::tempdir().unwrap();
    let uri = png_uri(2, 2);
    let many = format!(
        r#"<rect width="4" height="4"/>{}"#,
        format!(r#"<image width="2" height="2" href="{uri}"/>"#)
            .repeat(iqleb_image::MAX_SVG_PICTURES + 1)
    );
    assert!(svg_picture(&file(&dir, &svg(&many)), &|| false).is_err());
    let bad = svg(r#"<image width="4" height="4" href="data:image/png;base64,AAAA"/>"#);
    assert!(svg_picture(&file(&dir, &bad), &|| false).is_err());
    let linked = svg(r#"<image width="4" height="4" href="logo.png"/>"#);
    assert!(svg_picture(&file(&dir, &linked), &|| false).is_err());
}
