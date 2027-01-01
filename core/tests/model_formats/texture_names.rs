use iqleb_core::model::ModelFormat::Obj;
use iqleb_core::model::{
    attach_material_library, write_model, Cancel, Material, Model, ModelFormat, ModelLimits,
};

use super::support::{read, triangle};

const OBJ: &str = "mtllib m.mtl\nusemtl red\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";

fn attached(library: &str) -> Model {
    let mut model = read(Obj, OBJ.as_bytes());
    attach_material_library(
        &mut model,
        |_| Ok(Some(library.as_bytes().to_vec())),
        &ModelLimits::default(),
        &Cancel::never(),
    )
    .unwrap();
    model
}

#[test]
fn a_texture_name_with_spaces_stays_whole() {
    let model = attached("newmtl red\nmap_Kd my texture.png\n");
    assert_eq!(
        model.materials[0].texture.as_deref(),
        Some("my texture.png")
    );
}

#[test]
fn unsafe_texture_names_are_dropped_and_counted_on_read() {
    for name in [
        "../x.png",
        "sub/x.png",
        "sub\\x.png",
        "http://h/x.png",
        ".x.png",
    ] {
        let model = attached(&format!("newmtl red\nmap_Kd {name}\n"));
        assert_eq!(model.materials[0].texture, None, "{name}");
        assert!(
            model
                .dropped
                .contains(&("texture with an unsafe name".to_owned(), 1)),
            "{name}"
        );
    }
}

#[test]
fn unsafe_texture_names_are_not_written() {
    let model = Model {
        materials: vec![Material {
            name: "red".to_owned(),
            color: None,
            texture: Some("../x.png".to_owned()),
        }],
        ..triangle()
    };
    let written = write_model(&model, ModelFormat::Obj, "x.mtl", &Cancel::never()).unwrap();
    let library = String::from_utf8(written.material_library.unwrap()).unwrap();
    assert!(!library.contains("map_Kd"), "{library}");
}

#[test]
fn a_library_name_with_two_dots_inside_it_is_looked_up() {
    let mut model = read(
        Obj,
        b"mtllib part..v2.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n",
    );
    let mut asked = false;
    attach_material_library(
        &mut model,
        |_| {
            asked = true;
            Ok(None)
        },
        &ModelLimits::default(),
        &Cancel::never(),
    )
    .unwrap();
    assert!(asked);
}

#[test]
fn a_texture_statement_with_options_takes_its_last_word() {
    let model = attached("newmtl red\nmap_Kd -s 1 1 1 wood.png\n");
    assert_eq!(model.materials[0].texture.as_deref(), Some("wood.png"));
}

#[test]
fn control_characters_and_nul_make_a_texture_name_unsafe() {
    for name in ["a\u{1}b.png", "a\u{0}b.png", "a\u{7f}b.png"] {
        let model = attached(&format!("newmtl red\nmap_Kd {name}\n"));
        assert_eq!(model.materials[0].texture, None, "{name:?}");
        assert!(
            model
                .dropped
                .contains(&("texture with an unsafe name".to_owned(), 1)),
            "{name:?}"
        );
    }
}

#[test]
fn control_characters_and_nul_make_a_library_name_unsafe() {
    for name in ["a\u{1}b.mtl", "a\u{0}b.mtl", "a\u{7f}b.mtl"] {
        let text = format!("mtllib {name}\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n");
        let mut model = read(Obj, text.as_bytes());
        model.material_library = Some(name.to_owned());
        let mut asked = false;
        attach_material_library(
            &mut model,
            |_| {
                asked = true;
                Ok(None)
            },
            &ModelLimits::default(),
            &Cancel::never(),
        )
        .unwrap();
        assert!(!asked, "{name:?}");
        assert!(
            model
                .dropped
                .contains(&("material library with an unsafe name".to_owned(), 1)),
            "{name:?}"
        );
    }
}
