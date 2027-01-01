use iqleb_core::model::ModelFormat::{Obj, Ply, Stl};
use iqleb_core::model::{model_notes, Material, Model, NoteClass, Range};

use super::support::{read, triangle, write};

#[test]
fn the_ply_writer_never_emits_a_control_character_from_a_header_line() {
    let model = Model {
        header: vec![
            "a\nend_header".to_owned(),
            "b\rc".to_owned(),
            "plain".to_owned(),
        ],
        ..triangle()
    };
    let bytes = write(&model, Ply);
    let end = bytes
        .windows(11)
        .position(|w| w == b"end_header\n")
        .unwrap();
    let head = std::str::from_utf8(&bytes[..end]).unwrap();
    assert!(head.lines().all(|line| !line.contains(char::is_control)));
    assert!(!head.contains("a\nend_header"));
    assert_eq!(read(Ply, &bytes).header, ["plain"]);
}

#[test]
fn the_obj_writer_never_emits_a_control_character_from_a_name() {
    let model = Model {
        ranges: vec![Range {
            object: Some("o\rv 9 9 9".into()),
            group: Some("g\tx".into()),
            material: Some(0),
            first: 0,
            count: 1,
        }],
        materials: vec![Material {
            name: "m\nv 9 9 9".to_owned(),
            color: Some([1.0, 0.0, 0.0, 1.0]),
            texture: None,
        }],
        ..triangle()
    };
    let written = iqleb_core::model::write_model(
        &model,
        Obj,
        "bad\nname.mtl",
        &iqleb_core::model::Cancel::never(),
    )
    .unwrap();
    let mut all = written.bytes.clone();
    all.extend(written.material_library.unwrap());
    let text = String::from_utf8(all).unwrap();
    assert!(text.chars().all(|c| c == '\n' || !c.is_control()));
    assert_eq!(read(Obj, &written.bytes).positions.len(), 3);
}

#[test]
fn an_obj_name_with_a_control_character_is_dropped_and_counted_on_read() {
    let text = "o a\rb\ng ok\nusemtl m\tx\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
    let model = read(Obj, text.as_bytes());
    assert_eq!(model.ranges[0].object, None);
    assert_eq!(model.ranges[0].group.as_deref(), Some("ok"));
    assert_eq!(model.ranges[0].material, None);
    assert!(model
        .dropped
        .contains(&("names with control characters".to_owned(), 2)));
}

#[test]
fn the_stl_writer_drops_and_counts_a_header_line_with_a_control_character() {
    let model = Model {
        header: vec![
            "a\u{7}b".to_owned(),
            "plain".to_owned(),
            "c\u{1b}[0m".to_owned(),
        ],
        ..triangle()
    };
    let bytes = write(&model, Stl);
    let header = &bytes[..80];
    assert!(header
        .iter()
        .all(|&byte| byte == 0 || !(byte as char).is_control()));
    assert!(header.starts_with(b"plain\0"));
    for target in [Stl, Ply] {
        assert!(model_notes(&model, target).iter().any(|note| {
            note.class == NoteClass::Dropped
                && note.feature == "header lines with control characters"
                && note.count == 2
        }));
    }
}
