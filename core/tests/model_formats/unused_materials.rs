use iqleb_core::model::{
    attach_material_library, model_notes, Cancel, Model, ModelFormat, ModelLimits,
};

use iqleb_core::ModelInspection;

use super::support::read;

const LIBRARY: &str =
    "newmtl red\nKd 1 0 0\nnewmtl bark\nmap_Kd bark.png\nnewmtl leaf\nmap_Kd leaf.png\n";

fn model(faces: &str) -> Model {
    model_with(faces, LIBRARY.as_bytes())
}

fn model_with(faces: &str, library: &[u8]) -> Model {
    let text = format!("mtllib m.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\n{faces}");
    let mut model = read(ModelFormat::Obj, text.as_bytes());
    attach_material_library(
        &mut model,
        |_| Ok(Some(library.to_vec())),
        &ModelLimits::default(),
        &Cancel::never(),
    )
    .unwrap();
    model
}

fn count(model: &Model, target: ModelFormat, feature: &str) -> Option<u64> {
    model_notes(model, target)
        .into_iter()
        .find(|note| note.feature == feature)
        .map(|note| note.count)
}

#[test]
fn only_materials_and_textures_that_a_face_uses_are_counted_as_lost() {
    for (faces, materials, textures) in [
        ("usemtl red\nusemtl bark\nf 1 2 3\nusemtl red\nf 1 2 3\nusemtl bark\nf 3 2 1\nusemtl leaf\n", Some(2), Some(1)),
        ("f 1 2 3\nusemtl leaf\n", None, None),
    ] {
        let model = model(faces);
        for target in [ModelFormat::Stl, ModelFormat::Ply] {
            let lost = ["materials", "texture references"]
                .map(|feature| count(&model, target, feature));
            assert_eq!(lost, [materials, textures], "{target:?}: {faces}");
        }
    }
}

#[test]
fn inspect_counts_only_materials_that_a_face_uses() {
    let model = model("usemtl red\nf 1 2 3\nusemtl leaf\n");

    assert_eq!(ModelInspection::from_model(&model).materials, 1);
}

const ODD_STATEMENTS: &[u8] = b"newmtl red\nNs 10\nmap_Kd ../red.png\nKd odd\nmap_Ks caf\xE9.png\n\
      newmtl leaf\nNs 10\nKs 1 1 1\nmap_Kd ../leaf.png\nKd odd\nmap_Ks caf\xE9.png\n\
      newmtl absent\nmap_Ks caf\xE9.png\n";

#[test]
fn the_statements_of_a_material_that_no_face_uses_are_not_counted_as_lost() {
    for faces in ["f 1 2 3\nusemtl red\nusemtl leaf\n", "f 1 2 3\n"] {
        let model = model_with(faces, ODD_STATEMENTS);
        assert!(model.dropped.is_empty(), "{:?}", model.dropped);
    }
}

#[test]
fn the_statements_of_a_used_material_are_counted_beside_an_unused_one() {
    let model = model_with("usemtl red\nf 1 2 3\nusemtl leaf\n", ODD_STATEMENTS);
    for (feature, lost) in [
        ("material properties", 3),
        ("texture with an unsafe name", 1),
    ] {
        assert_eq!(
            count(&model, ModelFormat::Stl, feature),
            Some(lost),
            "{feature}"
        );
    }
}

#[test]
fn a_material_whose_name_is_not_utf8_is_counted_after_an_unused_one() {
    let model = model_with(
        "f 1 2 3\nusemtl leaf\n",
        b"newmtl leaf\nnewmtl caf\xE9\nd \xE9\n",
    );
    assert_eq!(
        count(&model, ModelFormat::Stl, "material properties"),
        Some(2)
    );
}
