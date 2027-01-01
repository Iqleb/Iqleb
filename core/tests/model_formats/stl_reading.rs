use iqleb_core::model::ModelFormat::Stl;

use super::support::{fixture, read, stl_binary, triangle, try_read, write};
use iqleb_core::model::{Model, ModelLimits};

#[test]
fn binary_and_ascii_cubes_read_to_the_same_triangles() {
    let binary = read(Stl, &fixture("cube.binary.stl"));
    let ascii = read(Stl, &fixture("cube.ascii.stl"));
    assert_eq!(binary.triangles.len(), 12);
    assert_eq!(binary.positions.len(), 36);
    assert_eq!(binary.positions, ascii.positions);
    assert_eq!(binary.triangles, ascii.triangles);
    assert_eq!(binary.header, ["Iqleb test cube"]);
    assert_eq!(ascii.header, ["cube"]);
    assert!(binary.facet_normals.is_some() && ascii.facet_normals.is_some());
}

#[test]
fn binary_output_is_deterministic_and_reads_back_exactly() {
    let model = read(Stl, &fixture("cube.binary.stl"));
    let first = write(&model, Stl);
    assert_eq!(first, write(&model, Stl));
    assert_eq!(first, fixture("cube.binary.stl"));
}

#[test]
fn a_binary_file_that_starts_with_solid_is_still_binary() {
    let mut bytes = stl_binary(2, 2);
    bytes[..5].copy_from_slice(b"solid");
    let model = read(Stl, &bytes);
    assert_eq!(model.triangles.len(), 2);
}

#[test]
fn nonzero_attribute_bytes_are_counted_as_dropped() {
    let mut bytes = stl_binary(2, 2);
    bytes[84 + 48] = 7;
    let model = read(Stl, &bytes);
    assert_eq!(model.dropped, [("attribute bytes".to_owned(), 1)]);
}

#[test]
fn a_header_that_is_not_text_is_dropped_and_zero_normals_are_absent() {
    let mut bytes = stl_binary(1, 1);
    bytes[..4].copy_from_slice(&[0xff, 0xfe, 1, 2]);
    bytes[84..96].fill(0);
    let model = read(Stl, &bytes);
    assert!(model.header.is_empty());
    assert_eq!(model.dropped.len(), 1);
    assert!(model.facet_normals.is_none());
}

#[test]
fn two_solids_in_one_ascii_file_are_refused() {
    let one = String::from_utf8(fixture("cube.ascii.stl")).unwrap();
    let both = format!("{one}{one}");
    assert_eq!(
        try_read(Stl, both.as_bytes(), &ModelLimits::default()).unwrap_err(),
        "model-stl-multiple-solids"
    );
}

#[test]
fn ascii_without_endsolid_is_damaged_not_a_refusal() {
    let text = String::from_utf8(fixture("cube.ascii.stl")).unwrap();
    let cut = text.trim_end().trim_end_matches("endsolid cube").to_owned();
    let error = try_read(Stl, cut.as_bytes(), &ModelLimits::default()).unwrap_err();
    assert!(error.contains("damaged"), "{error}");
}

#[test]
fn a_non_ascii_header_written_by_iqleb_reads_back() {
    let model = Model {
        header: vec!["küche".to_owned()],
        ..triangle()
    };
    let again = read(Stl, &write(&model, Stl));
    assert_eq!(again.header, ["küche"]);
    assert!(again.dropped.is_empty());
}

#[test]
fn a_solid_named_solid_is_one_solid() {
    let text = "solid solid\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid solid\n";
    assert_eq!(read(Stl, text.as_bytes()).triangles.len(), 1);
}

#[test]
fn an_ascii_name_with_a_control_character_is_dropped_and_counted() {
    let text = "solid x\rend_header\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid\n";
    let model = read(Stl, text.as_bytes());
    assert!(model.header.is_empty());
    assert_eq!(
        model.dropped,
        [("header bytes that are not text".to_owned(), 1)]
    );
}

#[test]
fn a_binary_header_is_never_written_starting_with_solid() {
    let model = Model {
        header: vec!["solid made by a PLY comment".to_owned()],
        ..triangle()
    };
    let bytes = write(&model, Stl);
    assert!(!bytes.starts_with(b"solid"));
    assert_eq!(read(Stl, &bytes).triangles.len(), 1);
}

#[test]
fn a_byte_order_mark_before_an_ascii_solid_is_skipped() {
    let text = "\u{feff}solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid t\n";
    let model = read(Stl, text.as_bytes());
    assert_eq!(model.header, ["t"]);
    assert_eq!(model.triangles.len(), 1);
}

#[test]
fn facets_after_endsolid_are_counted_not_ignored() {
    let text = "solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nendloop\n";
    let model = read(Stl, text.as_bytes());
    assert_eq!(model.triangles.len(), 1);
    assert_eq!(model.dropped, [("data after endsolid".to_owned(), 4)]);
}

#[test]
fn a_cut_short_binary_file_that_starts_with_solid_is_refused_for_its_size() {
    let mut bytes = stl_binary(3, 2);
    bytes[..5].copy_from_slice(b"solid");
    assert_eq!(
        try_read(Stl, &bytes, &ModelLimits::default()).unwrap_err(),
        "model-stl-size"
    );
}

const ONE_FACET: &str = "solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid t";

#[test]
fn an_ascii_stl_padded_with_nul_bytes_is_read_as_ascii() {
    for tail in [
        "\0\0\0\0",
        "\n\0\0\0\0",
        "\n\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0",
    ] {
        let model = read(Stl, format!("{ONE_FACET}{tail}").as_bytes());
        assert_eq!(model.triangles.len(), 1, "{tail:?}");
        assert_eq!(model.header, ["t"]);
        assert!(model.dropped.is_empty(), "{tail:?}");
    }
}

#[test]
fn a_binary_file_that_starts_with_solid_and_has_extra_bytes_is_refused_for_its_size() {
    let mut bytes = stl_binary(1, 2);
    bytes[..11].copy_from_slice(b"solid again");
    assert_eq!(
        try_read(Stl, &bytes, &ModelLimits::default()).unwrap_err(),
        "model-stl-size"
    );
    bytes.extend_from_slice(&[0; 7]);
    assert_eq!(
        try_read(Stl, &bytes, &ModelLimits::default()).unwrap_err(),
        "model-stl-size"
    );
}
