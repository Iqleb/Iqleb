use iqleb_core::model::ModelFormat::{Obj, Ply, Stl};
use iqleb_core::model::{model_notes, ModelFormat, NoteClass};

use super::support::read;

const ORPHAN_WITH_NORMALS: &str =
    "v 0 0 0\nv 1 0 0\nv 0 1 0\nv 5 5 5\nvn 0 0 1\nvn 0 0 1\nvn 0 0 1\nf 1//1 2//2 3//3\n";
const ORPHAN_WITH_UVS: &str =
    "v 0 0 0\nv 1 0 0\nv 0 1 0\nv 5 5 5\nvt 0 0\nvt 1 0\nvt 0 1\nf 1/1 2/2 3/3\n";

fn notes(text: &str, target: ModelFormat) -> Vec<(NoteClass, String, u64)> {
    model_notes(&read(Obj, text.as_bytes()), target)
        .into_iter()
        .map(|note| (note.class, note.feature, note.count))
        .collect()
}

fn has(found: &[(NoteClass, String, u64)], class: NoteClass, feature: &str, count: u64) -> bool {
    found.contains(&(class, feature.to_owned(), count))
}

#[test]
fn zero_normals_for_an_unreferenced_vertex_are_reported_only_where_normals_are_kept() {
    let zero = "unreferenced vertices given zero normals";
    assert!(!notes(ORPHAN_WITH_NORMALS, Stl)
        .iter()
        .any(|note| note.1 == zero));
    for target in [Obj, Ply] {
        assert!(has(
            &notes(ORPHAN_WITH_NORMALS, target),
            NoteClass::Representation,
            zero,
            1
        ));
    }
}

#[test]
fn zero_texture_coordinates_for_an_unreferenced_vertex_are_reported_only_for_obj() {
    let zero = "unreferenced vertices given zero texture coordinates";
    for target in [Stl, Ply] {
        assert!(!notes(ORPHAN_WITH_UVS, target)
            .iter()
            .any(|note| note.1 == zero));
    }
    assert!(has(
        &notes(ORPHAN_WITH_UVS, Obj),
        NoteClass::Representation,
        zero,
        1
    ));
}

#[test]
fn an_unreferenced_vertex_is_reported_as_left_out_of_an_stl() {
    let found = notes(ORPHAN_WITH_NORMALS, Stl);
    assert!(has(&found, NoteClass::Dropped, "unreferenced vertices", 1));
    assert!(!notes(ORPHAN_WITH_NORMALS, Obj)
        .iter()
        .any(|note| note.1 == "unreferenced vertices"));
}

#[test]
fn shared_vertices_are_counted_over_the_vertices_a_triangle_uses() {
    let found = notes(
        "v 0 0 0\nv 1 0 0\nv 0 1 0\nv 1 1 0\nv 5 5 5\nv 6 6 6\nf 1 2 3\nf 1 3 4\n",
        Stl,
    );
    assert!(has(
        &found,
        NoteClass::Representation,
        "shared vertices written once per triangle",
        2
    ));
    assert!(has(&found, NoteClass::Dropped, "unreferenced vertices", 2));
}
