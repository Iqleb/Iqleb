use super::model::Vertices;
use super::wkt::parse;

fn round_trip(text: &str) -> String {
    parse(text, &mut Vertices::default()).unwrap().to_wkt()
}

fn error(text: &str) -> String {
    parse(text, &mut Vertices::default()).unwrap_err()
}

#[test]
fn every_type_and_dimension_reads_back_as_the_same_text() {
    for text in [
        "POINT (1 2)",
        "POINT Z (1 2 3)",
        "POINT M (1 2 4)",
        "POINT ZM (1 2 3 4)",
        "POINT EMPTY",
        "LINESTRING (0 0, 1 1.5)",
        "POLYGON ((0 0, 1 0, 1 1, 0 0), (0.25 0.25, 0.5 0.25, 0.5 0.5, 0.25 0.25))",
        "MULTIPOINT ((1 2), (3 4))",
        "MULTILINESTRING ((0 0, 1 1), (2 2, 3 3))",
        "MULTIPOLYGON (((0 0, 1 0, 1 1, 0 0)), ((5 5, 6 5, 6 6, 5 5)))",
        "GEOMETRYCOLLECTION (POINT (1 2), LINESTRING Z (0 0 1, 1 1 2))",
        "GEOMETRYCOLLECTION Z (POINT Z (1 2 3), LINESTRING Z (0 0 1, 1 1 2))",
        "GEOMETRYCOLLECTION ZM (POINT ZM (1 2 3 4))",
        "GEOMETRYCOLLECTION EMPTY",
        "POLYGON EMPTY",
    ] {
        assert_eq!(round_trip(text), text);
    }
}

#[test]
fn keywords_are_case_insensitive_and_multipoint_may_omit_inner_parentheses() {
    assert_eq!(round_trip("point z (1 2 3)"), "POINT Z (1 2 3)");
    assert_eq!(
        round_trip("MULTIPOINT (1 2, 3 4)"),
        "MULTIPOINT ((1 2), (3 4))"
    );
}

#[test]
fn numbers_keep_their_exact_shortest_form() {
    assert_eq!(round_trip("POINT (0.1 1e-7)"), "POINT (0.1 0.0000001)");
    assert_eq!(round_trip("POINT (-0 5E3)"), "POINT (-0 5000)");
}

#[test]
fn curves_and_surfaces_are_refused_by_name() {
    for name in [
        "CIRCULARSTRING",
        "COMPOUNDCURVE",
        "CURVEPOLYGON",
        "MULTICURVE",
        "MULTISURFACE",
        "POLYHEDRALSURFACE",
        "TIN",
        "TRIANGLE",
    ] {
        assert!(
            error(&format!("{name} (0 0, 1 1)")).contains(name),
            "{name}"
        );
    }
}

#[test]
fn malformed_text_is_refused_with_its_position() {
    assert!(error("POINT (1)").contains("expected a finite number"));
    assert!(error("POINT (1 2").contains("expected ')'"));
    assert!(error("POINT (1 2) extra").contains("unexpected text"));
    assert!(error("").contains("expected a geometry type"));
    assert!(error("BLOB (1 2)").contains("BLOB"));
    assert!(error("POINT (nan 2)").contains("finite number"));
}

#[test]
fn nesting_and_size_are_bounded() {
    let mut text = String::from("POINT (1 2)");
    for _ in 0..20 {
        text = format!("GEOMETRYCOLLECTION ({text})");
    }
    assert!(error(&text).contains("nested deeper than 16"));
    let mut vertices = Vertices {
        count: super::model::MAX_VERTICES,
    };
    assert!(parse("POINT (1 2)", &mut vertices)
        .unwrap_err()
        .contains("vertices"));
}

#[test]
fn folder_name_bytes_are_counted_once_per_placemark_at_every_depth() {
    let root = super::xml::parse(
        b"<kml><Folder><name>ab</name><Placemark/><Folder><name>cde</name><Placemark/><Placemark/></Folder></Folder></kml>",
    )
    .unwrap();
    assert_eq!(super::kml::repeated_folder_bytes(&root, 0), 17);
}

#[test]
fn folder_name_bytes_stop_at_the_largest_count() {
    let root =
        super::xml::parse(b"<kml><Folder><name>ab</name><Placemark/><Placemark/></Folder></kml>")
            .unwrap();
    assert_eq!(
        super::kml::repeated_folder_bytes(&root, u64::MAX - 1),
        u64::MAX
    );
}
