use iqleb_image::{svg_picture_sized, ImageError, SvgPicture, SvgSize, VectorPicture};

const NS: &str = r#"xmlns="http://www.w3.org/2000/svg""#;

fn drawing(body: &str) -> String {
    format!(r#"<svg {NS} width="40" height="30">{body}</svg>"#)
}

fn picture(svg: &str, size: Option<&str>) -> Result<SvgPicture, ImageError> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("drawing.svg");
    std::fs::write(&path, svg).unwrap();
    svg_picture_sized(
        &path,
        size.map(|size| SvgSize::parse(size).unwrap()),
        &|| false,
    )
}

fn vector(svg: &str, size: Option<&str>) -> VectorPicture {
    match picture(svg, size).unwrap() {
        SvgPicture::Vector(picture) => picture,
        SvgPicture::Raster { reason, .. } => panic!("drawn as one picture: {reason:?}"),
    }
}

fn widths(picture: &VectorPicture) -> Vec<u32> {
    picture
        .objects
        .iter()
        .filter(|object| object.dictionary.contains("/Subtype /Image"))
        .filter_map(|object| {
            let at = object.dictionary.find("/Width ")? + "/Width ".len();
            object.dictionary[at..]
                .split_whitespace()
                .next()?
                .parse()
                .ok()
        })
        .collect()
}

const BLURRED: &str = r##"<filter id="f"><feGaussianBlur stdDeviation="2"/></filter><rect x="5" y="5" width="20" height="20" filter="url(#f)"/><rect x="30" width="5" height="5" fill="#f00"/>"##;

#[test]
fn the_page_and_the_vector_drawing_do_not_change_with_the_size() {
    let plain =
        r##"<rect width="10" height="10" fill="#f00"/><path d="M0 0L40 30" stroke="#000"/>"##;
    let (base, scaled) = (
        vector(&drawing(plain), None),
        vector(&drawing(plain), Some("4x")),
    );
    assert_eq!((scaled.width, scaled.height), (base.width, base.height));
    assert_eq!(scaled.shapes, base.shapes);
    assert!(scaled.rasterised.is_empty() && widths(&scaled).is_empty());
    let content = |picture: &VectorPicture| {
        picture
            .objects
            .iter()
            .map(|o| o.dictionary.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(content(&scaled), content(&base));
}

#[test]
fn the_size_sets_the_resolution_of_the_parts_drawn_as_pictures_in_place() {
    let svg = drawing(BLURRED);
    let default = vector(&svg, None);
    let one = vector(&svg, Some("1x"));
    let four = vector(&svg, Some("4x"));
    assert_eq!((four.width, four.height), (40, 30));
    assert_eq!(four.shapes, default.shapes);
    assert_eq!(four.rasterised, default.rasterised);
    let (default, one, four) = (widths(&default), widths(&one), widths(&four));
    assert!(!default.is_empty() && default.len() == one.len() && one.len() == four.len());
    for ((d, o), f) in default.iter().zip(&one).zip(&four) {
        assert_eq!(
            (*d, *f),
            (o * 2, o * 4),
            "default is twice the page, 1x is the page"
        );
    }
}

#[test]
fn a_size_too_large_is_refused_instead_of_falling_back_to_a_lower_resolution() {
    let wide = format!(r#"<svg {NS} width="1000" height="10">{BLURRED}</svg>"#);
    let error = picture(&wide, Some("64x")).unwrap_err();
    assert!(
        matches!(error, ImageError::AxisTooLarge { .. }),
        "{error:?}"
    );
    let big = format!(r#"<svg {NS} width="8192" height="8192">{BLURRED}</svg>"#);
    let error = picture(&big, Some("4x")).unwrap_err();
    assert!(matches!(error, ImageError::NeedsMemory { .. }), "{error:?}");
}

#[test]
fn a_scale_a_target_width_comes_to_outside_the_range_is_refused() {
    let svg = drawing(BLURRED);
    let error = picture(&svg, Some("2w")).unwrap_err();
    assert!(
        matches!(error, ImageError::UnsupportedSvg { .. }),
        "{error:?}"
    );
}

#[test]
fn a_whole_file_drawn_as_one_picture_follows_the_size_too() {
    let svg = drawing(
        r##"<rect width="40" height="30" fill="#00f" style="mix-blend-mode:plus-lighter"/>"##,
    );
    match picture(&svg, Some("2x")).unwrap() {
        SvgPicture::Raster { image, .. } => {
            assert_eq!((image.width(), image.height()), (80, 60));
            assert_eq!(image.resolution().unwrap().x, 192.0);
        }
        SvgPicture::Vector(_) => panic!("plus-lighter is not drawn as a vector"),
    }
}
