use iqleb_core::model::{
    attach_material_library, Cancel, Material, Model, ModelFormat, ModelLimits,
};

use super::support::read;

const OBJ: &str = "mtllib a.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nusemtl red\nf 1 2 3\n";

fn attached(library: &[u8]) -> Model {
    attached_to(OBJ, library)
}

fn attached_to(obj: &str, library: &[u8]) -> Model {
    let mut model = read(ModelFormat::Obj, obj.as_bytes());
    attach_material_library(
        &mut model,
        |_| Ok(Some(library.to_vec())),
        &ModelLimits::default(),
        &Cancel::never(),
    )
    .unwrap();
    model
}

fn dropped(model: &Model) -> Vec<(&str, u64)> {
    model
        .dropped
        .iter()
        .map(|(name, count)| (name.as_str(), *count))
        .collect()
}

fn red(color: [f32; 4]) -> Vec<Material> {
    vec![Material {
        name: "red".into(),
        color: Some(color),
        texture: None,
    }]
}

#[test]
fn a_colour_or_an_alpha_that_is_no_number_is_counted_and_the_last_good_one_stays() {
    for odd in [
        "Kd spectral red.rfl 1",
        "Kd 1 x 0",
        "Kd 1 nan 0",
        "Kd 1 1e99 0",
        "d solid",
        "d inf",
    ] {
        let model = attached(format!("newmtl red\nKd 0.5 0.25 0\nd 0.5\n{odd}\n").as_bytes());
        assert_eq!(model.materials, red([0.5, 0.25, 0.0, 0.5]), "{odd}");
        assert_eq!(dropped(&model), [("material properties", 1)], "{odd}");
    }
}

#[test]
fn a_comment_that_is_not_utf8_is_skipped_like_any_comment() {
    let model = attached(b"# Mat\xE9riaux\nnewmtl red\n  # caf\xE9\nKd 1 0 0\n");
    assert_eq!(model.materials, red([1.0, 0.0, 0.0, 1.0]));
    assert_eq!(dropped(&model), []);
}

#[test]
fn a_statement_that_is_not_utf8_is_counted_and_names_no_texture() {
    let model = attached(b"newmtl red\nKd 1 0 0\nmap_Kd caf\xE9.png\nmap_Ks caf\xE9.png\n");
    assert_eq!(model.materials, red([1.0, 0.0, 0.0, 1.0]));
    assert_eq!(dropped(&model), [("material properties", 2)]);
}

#[test]
fn a_material_whose_name_is_not_utf8_is_counted_and_matches_no_other() {
    let model = attached(b"newmtl red\nKd 1 0 0\nnewmtl caf\xE9\nKd 0 0 1\nd 0.5\n");
    assert_eq!(model.materials, red([1.0, 0.0, 0.0, 1.0]));
    assert_eq!(dropped(&model), [("material properties", 1)]);

    let obj = OBJ.replace("red", "caf\u{fffd}");
    let model = attached_to(&obj, b"newmtl caf\xE9\nKd 0 0 1\n");
    assert_eq!(model.materials[0].color, None);
    assert_eq!(dropped(&model), [("material properties", 1)]);
}

#[test]
fn a_replacement_character_written_in_the_file_is_text_like_any_other() {
    let model = attached("newmtl red\nmap_Kd a\u{fffd}.png\n".as_bytes());
    assert_eq!(model.materials[0].texture.as_deref(), Some("a\u{fffd}.png"));
    assert_eq!(dropped(&model), []);
}

#[test]
fn a_library_in_utf16_gives_no_colour_and_a_note() {
    let text = "newmtl red\nKd 1 0 0\n".encode_utf16();
    let library: Vec<u8> = [0xFF, 0xFE]
        .into_iter()
        .chain(text.flat_map(u16::to_le_bytes))
        .collect();
    let model = attached(&library);
    assert_eq!(model.materials[0].color, None);
    assert_eq!(dropped(&model), [("material properties", 1)]);
}
