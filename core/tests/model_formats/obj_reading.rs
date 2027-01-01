use iqleb_core::model::ModelFormat::{Obj, Ply};
use iqleb_core::model::ModelLimits;

use super::support::{fixture, read, triangle, try_read, write};

#[test]
fn the_cube_keeps_vertex_order_and_splits_only_for_attributes() {
    let model = read(Obj, &fixture("cube.obj"));
    assert_eq!(model.triangles.len(), 12);
    assert_eq!(model.polygons_triangulated, 6);
    assert_eq!(
        &model.positions[..8],
        &[
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ]
    );
    assert!(model.positions.len() > 8);
    assert_eq!(model.uvs.as_ref().unwrap().len(), model.positions.len());
    assert_eq!(model.normals.as_ref().unwrap().len(), model.positions.len());
    assert_eq!(model.material_library.as_deref(), Some("cube.mtl"));
    assert_eq!(model.dropped, [("smoothing groups".to_owned(), 6)]);
}

#[test]
fn a_comment_that_is_not_utf8_is_skipped_like_any_other() {
    let source = b"# Mat\xE9riaux\r\nv 0 0 0\nv 1 0 0\n \t# caf\xE9\nv 0 1 0\nf 1 2 3\n#\xFF";
    let plain = b"# Materiaux\r\nv 0 0 0\nv 1 0 0\n \t# cafe\nv 0 1 0\nf 1 2 3\n#";
    assert_eq!(read(Obj, source), read(Obj, plain));
}

#[test]
fn a_name_or_statement_that_is_not_utf8_is_refused_with_its_line() {
    for line in [
        &b"o caf\xE9"[..],
        b"usemtl caf\xE9",
        b"caf\xE9 # note",
        b"v 0 0 0 # \xE9",
    ] {
        let source = [b"# first\nv 0 0 0\n", line, b"\n"].concat();
        let error = try_read(Obj, &source, &ModelLimits::default())
            .unwrap_err()
            .to_string();
        assert!(error.contains("line 3 is not valid UTF-8 text"), "{error}");
    }
}

#[test]
fn groups_objects_and_materials_become_ranges_of_faces() {
    let model = read(Obj, &fixture("cube.obj"));
    let names: Vec<_> = model
        .ranges
        .iter()
        .map(|r| {
            (
                r.object.as_deref(),
                r.group.as_deref(),
                r.material,
                r.first,
                r.count,
            )
        })
        .collect();
    assert_eq!(
        names,
        [
            (Some("cube"), Some("side0"), Some(0), 0, 6),
            (Some("cube"), Some("side1"), Some(1), 6, 6)
        ]
    );
    let materials: Vec<_> = model.materials.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(materials, ["red", "textured"]);
}

#[test]
fn an_obj_written_back_reads_to_the_same_model() {
    let model = read(Obj, &fixture("cube.obj"));
    let again = read(Obj, &write(&model, Obj));
    assert_eq!(again.positions, model.positions);
    assert_eq!(again.triangles, model.triangles);
    assert_eq!(again.uvs, model.uvs);
    assert_eq!(again.normals, model.normals);
    assert_eq!(again.ranges, model.ranges);
}

#[test]
fn negative_indices_count_back_from_the_vertices_read_so_far() {
    let model = read(Obj, b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf -3 -2 -1\n");
    assert_eq!(model.triangles, [[0, 1, 2]]);
}

#[test]
fn a_polygon_is_fanned_and_counted() {
    let model = read(Obj, b"v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1 2 3 4\n");
    assert_eq!(model.triangles, [[0, 1, 2], [0, 2, 3]]);
    assert_eq!(model.polygons_triangulated, 1);
}

#[test]
fn unsupported_statements_and_extra_vertex_values_are_counted() {
    let text = b"v 0 0 0 1\nv 1 0 0 1 0 0\nv 0 1 0\nl 1 2\np 1\ncurv 0 1 1\nf 1 2 3\n";
    let model = read(Obj, text);
    let dropped: Vec<_> = model
        .dropped
        .iter()
        .map(|(n, c)| (n.as_str(), *c))
        .collect();
    assert_eq!(
        dropped,
        [
            ("vertex weights", 1),
            ("vertex colours", 1),
            ("line elements", 1),
            ("point elements", 1),
            ("unsupported statements", 1)
        ]
    );
}

#[test]
fn attributes_missing_on_some_corners_are_dropped_not_invented() {
    let text = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nvn 0 0 1\nf 1//1 2 3\n";
    let model = read(Obj, text);
    assert!(model.normals.is_none());
    assert_eq!(model.dropped, [("vertex normals".to_owned(), 1)]);
}

#[test]
fn bad_references_are_damage_with_the_line_number() {
    for text in [
        &b"v 0 0 0\nf 1 2 3\n"[..],
        b"v 0 0 0\nf 0 0 0\n",
        b"v 0 0 0\nv 1 0 0\nf 1 2\n",
    ] {
        let error = try_read(Obj, text, &ModelLimits::default()).unwrap_err();
        assert!(
            error.contains("damaged") && error.contains("line"),
            "{error}"
        );
    }
}

#[test]
fn a_model_without_faces_is_refused() {
    assert_eq!(
        try_read(Obj, b"v 0 0 0\n", &ModelLimits::default()).unwrap_err(),
        "model-no-faces"
    );
}

const TRIANGLE: &str = "v 0 0 0\nv 1 0 0\nv 0 1 0\n";

fn represented(
    model: &iqleb_core::model::Model,
    target: iqleb_core::model::ModelFormat,
) -> Vec<(String, u64)> {
    iqleb_core::model::model_notes(model, target)
        .into_iter()
        .filter(|note| note.class == iqleb_core::model::NoteClass::Representation)
        .map(|note| (note.feature, note.count))
        .collect()
}

#[test]
fn a_byte_order_mark_before_the_first_statement_is_skipped() {
    let model = read(Obj, format!("\u{feff}{TRIANGLE}f 1 2 3\n").as_bytes());
    assert_eq!(model.positions.len(), 3);
    assert!(model.dropped.is_empty());
}

#[test]
fn an_unreferenced_vertex_gets_a_counted_zero_texture_coordinate() {
    let text = format!("{TRIANGLE}v 5 5 5\nvt 0 0\nvt 1 0\nvt 0 1\nf 1/1 2/2 3/3\n");
    let model = read(Obj, text.as_bytes());
    assert_eq!(model.uvs.as_ref().unwrap().len(), 4);
    assert!(represented(&model, Obj).contains(&(
        "unreferenced vertices given zero texture coordinates".to_owned(),
        1
    )));
}

#[test]
fn an_unreferenced_vertex_gets_a_counted_zero_normal() {
    let text = format!("{TRIANGLE}v 5 5 5\nvn 0 0 1\nvn 0 0 1\nvn 0 0 1\nf 1//1 2//2 3//3\n");
    let model = read(Obj, text.as_bytes());
    assert_eq!(model.normals.as_ref().unwrap()[3], [0.0; 3]);
    assert!(represented(&model, Ply)
        .contains(&("unreferenced vertices given zero normals".to_owned(), 1)));
}

#[test]
fn one_corner_without_a_texture_coordinate_drops_them_all_with_a_count() {
    let text = format!("{TRIANGLE}vt 0 0\nvt 1 0\nvt 0 1\nf 1/1 2/2 3\n");
    let model = read(Obj, text.as_bytes());
    assert_eq!(model.uvs, None);
    assert_eq!(model.dropped, [("texture coordinates".to_owned(), 3)]);
}

#[test]
fn one_corner_without_a_normal_drops_them_all_with_a_count() {
    let text = format!("{TRIANGLE}vn 0 0 1\nvn 0 0 1\nf 1//1 2//2 3\n");
    let model = read(Obj, text.as_bytes());
    assert_eq!(model.normals, None);
    assert_eq!(model.dropped, [("vertex normals".to_owned(), 2)]);
}

#[test]
fn a_range_that_returns_to_no_name_writes_no_empty_name_line() {
    use iqleb_core::model::{Material, Model, Range};
    let model = Model {
        triangles: vec![[0, 1, 2], [0, 1, 2]],
        materials: vec![Material {
            name: "m".to_owned(),
            color: None,
            texture: None,
        }],
        ranges: vec![
            Range {
                object: Some("a".into()),
                group: Some("b".into()),
                material: Some(0),
                first: 0,
                count: 1,
            },
            Range {
                object: None,
                group: None,
                material: None,
                first: 1,
                count: 1,
            },
        ],
        ..triangle()
    };
    let text = String::from_utf8(write(&model, Obj)).unwrap();
    for line in text.lines() {
        assert!(!matches!(line.trim_end(), "o" | "g" | "usemtl"), "{line:?}");
    }
    assert_eq!(text.lines().filter(|l| l.starts_with("f ")).count(), 2);
}

#[test]
fn a_material_named_twice_is_one_material() {
    let text = format!("{TRIANGLE}usemtl a\nf 1 2 3\nusemtl b\nf 1 2 3\nusemtl a\nf 1 2 3\n");
    let model = read(Obj, text.as_bytes());
    assert_eq!(model.materials.len(), 2);
    let used: Vec<_> = model.ranges.iter().map(|range| range.material).collect();
    assert_eq!(used, [Some(0), Some(1), Some(0)]);
}

#[test]
fn a_model_without_materials_writes_no_library_line() {
    let written = iqleb_core::model::write_model(
        &triangle(),
        Obj,
        "x.mtl",
        &iqleb_core::model::Cancel::never(),
    )
    .unwrap();
    assert!(!String::from_utf8(written.bytes).unwrap().contains("mtllib"));
    assert!(written.material_library.is_none());
}

#[test]
fn a_name_read_again_with_the_same_text_keeps_one_allocation() {
    let name = "n".repeat(65_000);
    let text = format!(
        "{TRIANGLE}o {name}\nf 1 2 3\no {name}\ng {name}\nf 1 2 3\ng {name}\nusemtl m\nf 1 2 3\n"
    );
    let model = read(Obj, text.as_bytes());
    assert_eq!(model.ranges.len(), 3);
    let first = model.ranges[0].object.as_ref().unwrap();
    for range in &model.ranges[1..] {
        assert!(std::sync::Arc::ptr_eq(
            first,
            range.object.as_ref().unwrap()
        ));
    }
    let group = model.ranges[1].group.as_ref().unwrap();
    assert!(std::sync::Arc::ptr_eq(
        group,
        model.ranges[2].group.as_ref().unwrap()
    ));
}
