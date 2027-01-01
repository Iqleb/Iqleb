use iqleb_core::model::{attach_material_library, Cancel, ModelFormat, ModelLimits};
use iqleb_core::model::{write_model, ModelFormat::Obj};

use super::support::{fixture, read, try_read};

fn attach(
    model: &mut iqleb_core::model::Model,
    library: Option<Vec<u8>>,
    limits: &ModelLimits,
) -> Result<(), iqleb_core::model::ModelError> {
    attach_material_library(model, |_| Ok(library), limits, &Cancel::never())
}

fn cube() -> iqleb_core::model::Model {
    let mut model = read(Obj, &fixture("cube.obj"));
    attach(
        &mut model,
        Some(fixture("cube.mtl")),
        &ModelLimits::default(),
    )
    .unwrap();
    model
}

fn dropped(model: &iqleb_core::model::Model) -> Vec<(&str, u64)> {
    model
        .dropped
        .iter()
        .map(|(n, c)| (n.as_str(), *c))
        .collect()
}

#[test]
fn the_library_gives_base_colours_textures_and_counts_what_it_ignores() {
    let model = cube();
    assert_eq!(model.materials[0].color, Some([0.8, 0.1, 0.1, 1.0]));
    assert_eq!(model.materials[0].texture, None);
    assert_eq!(model.materials[1].color, Some([1.0, 1.0, 1.0, 1.0]));
    assert_eq!(model.materials[1].texture.as_deref(), Some("cube.png"));
    assert!(dropped(&model).contains(&("material properties", 4)));
}

#[test]
fn a_missing_library_is_reported_not_fatal() {
    let mut model = read(Obj, &fixture("no-library.obj"));
    attach(&mut model, None, &ModelLimits::default()).unwrap();
    assert!(dropped(&model).contains(&("material library that was not found", 1)));
    assert_eq!(model.materials.len(), 1);
}

#[test]
fn names_that_leave_the_folder_are_never_looked_up() {
    for name in [
        "../x.mtl",
        "sub/x.mtl",
        "sub\\x.mtl",
        "C:x.mtl",
        "http://h/x.mtl",
        ".hidden.mtl",
    ] {
        let text = format!("mtllib {name}\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n");
        let mut model = read(Obj, text.as_bytes());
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
        assert!(!asked, "{name}");
        assert!(
            dropped(&model).contains(&("material library with an unsafe name", 1)),
            "{name}"
        );
    }
}

#[test]
fn material_and_texture_counts_are_limited_at_n_and_n_plus_one() {
    let text = |n: usize| {
        let mut out = String::from("v 0 0 0\nv 1 0 0\nv 0 1 0\n");
        for i in 0..n {
            out += &format!("usemtl m{i}\nf 1 2 3\n");
        }
        out
    };
    let limits = ModelLimits {
        materials: 3,
        ..ModelLimits::default()
    };
    assert!(try_read(Obj, text(3).as_bytes(), &limits).is_ok());
    assert_eq!(
        try_read(Obj, text(4).as_bytes(), &limits).unwrap_err(),
        "model-material-count"
    );
    assert_eq!(
        try_read(Obj, text(24).as_bytes(), &limits).unwrap_err(),
        "model-material-count"
    );

    let library = |n: usize| {
        let mut out = String::new();
        for i in 0..n {
            out += &format!("newmtl m{i}\nmap_Kd t{i}.png\n");
        }
        out.into_bytes()
    };
    let limits = ModelLimits {
        textures: 2,
        ..ModelLimits::default()
    };
    let mut model = read(Obj, format!("mtllib a.mtl\n{}", text(3)).as_bytes());
    assert!(attach(&mut model, Some(library(3)), &limits).is_err());
    let mut model = read(Obj, format!("mtllib a.mtl\n{}", text(2)).as_bytes());
    assert!(attach(&mut model, Some(library(2)), &limits).is_ok());
}

#[test]
fn a_model_with_materials_writes_an_obj_and_a_library_that_read_back() {
    let model = cube();
    let written = write_model(&model, Obj, "beside.mtl", &Cancel::never()).unwrap();
    let text = String::from_utf8(written.bytes.clone()).unwrap();
    assert!(text.starts_with("mtllib beside.mtl\n"));
    let library = String::from_utf8(written.material_library.unwrap()).unwrap();
    assert_eq!(
        library,
        "newmtl red\nKd 0.8 0.1 0.1\nnewmtl textured\nKd 1 1 1\nmap_Kd cube.png\n"
    );
    let mut again = read(Obj, &written.bytes);
    attach(
        &mut again,
        Some(library.into_bytes()),
        &ModelLimits::default(),
    )
    .unwrap();
    assert_eq!(again.materials, model.materials);
    assert_eq!(again.ranges, model.ranges);
}

#[test]
fn only_obj_writes_a_library() {
    let model = cube();
    for format in [ModelFormat::Stl, ModelFormat::Ply] {
        let written = write_model(&model, format, "x.mtl", &Cancel::never()).unwrap();
        assert!(written.material_library.is_none());
    }
}

#[test]
fn looking_a_material_up_does_not_scan_every_material() {
    let obj = |n: usize| {
        let mut out = String::from("mtllib a.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\n");
        for i in 0..n {
            out += &format!("usemtl m{i}\nf 1 2 3\n");
        }
        out
    };
    let library = |last: usize| {
        format!("newmtl m{}\n", last - 1)
            .repeat(300_000)
            .into_bytes()
    };
    let timed = |materials: usize| {
        let mut model = read(Obj, obj(materials).as_bytes());
        let started = std::time::Instant::now();
        attach(
            &mut model,
            Some(library(materials)),
            &ModelLimits::default(),
        )
        .unwrap();
        started.elapsed()
    };
    let few = timed(1);
    let many = timed(4_000);
    assert!(
        many < few * 8 + std::time::Duration::from_millis(200),
        "{few:?} {many:?}"
    );
}

#[test]
fn a_cancelled_library_read_stops_and_names_cancellation() {
    let mut model = read(
        Obj,
        "mtllib a.mtl\nusemtl m\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n".as_bytes(),
    );
    let cancelled = || true;
    let error = attach_material_library(
        &mut model,
        |_| Ok(Some("newmtl m\nKd 1 1 1\n".repeat(40_000).into_bytes())),
        &ModelLimits::default(),
        &Cancel::when(&cancelled),
    )
    .unwrap_err();
    assert!(matches!(error, iqleb_core::model::ModelError::Cancelled));
}

#[test]
fn a_library_that_cannot_be_read_is_counted_and_the_material_names_are_kept() {
    let mut model = read(Obj, &fixture("cube.obj"));
    let names = model.materials.clone();
    attach_material_library(
        &mut model,
        |_| {
            Err(iqleb_core::model::ModelError::Io(std::io::Error::other(
                "x",
            )))
        },
        &ModelLimits::default(),
        &Cancel::never(),
    )
    .unwrap();
    assert!(dropped(&model).contains(&("material library that could not be read", 1)));
    assert_eq!(model.materials, names);
}

#[test]
fn a_library_name_too_long_for_the_filesystem_does_not_stop_the_conversion() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("long.obj");
    let name = "a".repeat(300);
    std::fs::write(
        &input,
        format!("mtllib {name}.mtl\nusemtl m\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n"),
    )
    .unwrap();
    let (_, report) =
        super::support::convert_file(&input, dir.path(), iqleb_core::OutputFormat::Ply).unwrap();
    assert!(super::support::note_columns(&report)
        .contains(&("material library that could not be read".to_owned(), 1)));
}

#[test]
fn looking_a_usemtl_name_up_does_not_scan_every_material() {
    let obj = |materials: usize| {
        let mut out = String::from("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n");
        for i in 0..300_000 {
            out += &format!("usemtl m{}\n", i % materials);
        }
        out
    };
    let timed = |materials: usize| {
        let text = obj(materials);
        let started = std::time::Instant::now();
        read(Obj, text.as_bytes());
        started.elapsed()
    };
    let few = timed(1);
    let many = timed(4_000);
    assert!(
        many < few * 8 + std::time::Duration::from_millis(200),
        "{few:?} {many:?}"
    );
}
