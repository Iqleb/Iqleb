use iqleb_core::model::ModelFormat::Obj;
use iqleb_core::model::{write_model, Cancel, Model, ModelFormat, ModelLimits, Range};

use super::support::{read, triangle, try_read};

const TRIANGLE: &str = "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";

#[test]
fn a_library_name_with_spaces_stays_whole() {
    let text = format!("mtllib my materials.mtl\n{TRIANGLE}");
    let model = read(Obj, text.as_bytes());
    assert_eq!(model.material_library.as_deref(), Some("my materials.mtl"));
    assert!(model.dropped.is_empty());
}

#[test]
fn texture_and_normal_lines_count_against_the_vertex_limit() {
    let limits = ModelLimits {
        vertices: 4,
        ..ModelLimits::default()
    };
    for keyword in ["vt 0 0", "vn 0 0 1"] {
        let text = |n: usize| format!("{TRIANGLE}{}", format!("{keyword}\n").repeat(n));
        assert!(
            try_read(Obj, text(4).as_bytes(), &limits).is_ok(),
            "{keyword}"
        );
        assert_eq!(
            try_read(Obj, text(5).as_bytes(), &limits).unwrap_err(),
            "model-vertex-count",
            "{keyword}"
        );
    }
}

#[test]
fn ranges_that_do_not_cover_the_triangles_still_write_every_triangle() {
    let model = Model {
        triangles: vec![[0, 1, 2], [2, 1, 0]],
        ranges: vec![Range {
            object: None,
            group: None,
            material: None,
            first: 0,
            count: 1,
        }],
        ..triangle()
    };
    let written = write_model(&model, ModelFormat::Obj, "x.mtl", &Cancel::never()).unwrap();
    let text = String::from_utf8(written.bytes).unwrap();
    assert_eq!(text.lines().filter(|l| l.starts_with("f ")).count(), 2);
}
