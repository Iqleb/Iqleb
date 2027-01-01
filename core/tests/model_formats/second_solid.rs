use iqleb_core::model::{ModelFormat, ModelLimits};

use super::support::{read, try_read};

const FACET: &str =
    "facet normal 0 0 1 outer loop vertex 0 0 0 vertex 1 0 0 vertex 0 1 0 endloop endfacet";

#[test]
fn a_second_solid_on_the_endsolid_line_is_refused() {
    for text in [
        format!("solid a\n{FACET}\nendsolid a solid b {FACET} endsolid b\n"),
        format!("solid a\n{FACET}\nendsolid a solid b\n{FACET}\nendsolid b\n"),
        format!("solid a\n{FACET}\nendsolid a solid b\nendsolid b\n"),
        format!("solid solid\n{FACET}\nendsolid solid b\n{FACET}\nendsolid b\n"),
    ] {
        assert_eq!(
            try_read(ModelFormat::Stl, text.as_bytes(), &ModelLimits::default()).unwrap_err(),
            "model-stl-multiple-solids",
            "{text}"
        );
    }
}

#[test]
fn a_name_that_holds_the_word_solid_is_not_a_second_solid() {
    for text in [
        format!("solid my solid part\n{FACET}\nendsolid my solid part\n\n"),
        format!("solid SOLID FACET\n{FACET}\nendsolid SOLID FACET\n"),
    ] {
        let model = read(ModelFormat::Stl, text.as_bytes());

        assert_eq!(model.triangles.len(), 1, "{text}");
        assert_eq!(model.dropped, [], "{text}");
    }
}

#[test]
fn a_joined_or_capitalized_second_solid_is_refused() {
    for boundary in [
        "asolid b",
        "a\nSolid b",
        "a\nSOLID b",
        "a SoLiD b",
        "aSOLID b",
        "a\nnext Solid b",
    ] {
        let text = format!("solid a\n{FACET}\nendsolid {boundary}\n{FACET}\nendsolid b\n");
        assert_eq!(
            try_read(ModelFormat::Stl, text.as_bytes(), &ModelLimits::default()).unwrap_err(),
            "model-stl-multiple-solids",
            "{boundary}"
        );
    }
}

#[test]
fn a_solid_word_in_a_name_or_a_trailing_line_keeps_the_trailing_line_count() {
    for text in [
        format!("solid nonsolid\n{FACET}\nendsolid nonsolid\nfacet normal 0 0 1\n"),
        format!("solid a\n{FACET}\nendsolid a\nExported by Solid Edge\n"),
    ] {
        let model = read(ModelFormat::Stl, text.as_bytes());

        assert_eq!(model.triangles.len(), 1, "{text}");
        assert_eq!(
            model.dropped,
            [("data after endsolid".to_owned(), 1)],
            "{text}"
        );
    }
}
