use std::cell::Cell;

use crate::common::cut_file::assert_cut_is_seen;
use iqleb_core::model::ModelFormat::{Obj, Ply, Stl};
use iqleb_core::model::{read_model, write_model, Cancel, ModelError, ModelLimits};
use iqleb_core::{
    convert_with_cancellation, ConversionCancellation, ConvertOptions, IqlebError, OutputFormat,
};

use super::support::{fixture, ply_binary, read, stl_binary, try_read};

fn limits() -> ModelLimits {
    ModelLimits::default()
}

#[test]
fn nan_and_infinite_coordinates_are_refused_with_the_index() {
    for token in ["nan", "NaN", "inf", "-inf", "infinity", "1e999"] {
        let obj = format!("v 0 0 0\nv 1 0 0\nv {token} 1 0\nf 1 2 3\n");
        assert_eq!(
            try_read(Obj, obj.as_bytes(), &limits()).unwrap_err(),
            "model-non-finite",
            "{token}"
        );
    }
    let error = read_model(
        Obj,
        b"v 0 0 0\nv 1 0 0\nv nan 1 0\nf 1 2 3\n",
        &limits(),
        &Cancel::never(),
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("index 2"), "{error}");
    let mut stl = stl_binary(1, 1);
    stl[84 + 12..84 + 16].copy_from_slice(&f32::NAN.to_le_bytes());
    assert_eq!(
        try_read(Stl, &stl, &limits()).unwrap_err(),
        "model-non-finite"
    );
    let ascii = "solid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex nan 1 0\nendloop\nendfacet\nendsolid\n";
    assert_eq!(
        try_read(Stl, ascii.as_bytes(), &limits()).unwrap_err(),
        "model-non-finite"
    );
    let mut ply = ply_binary(3, 1, &[]);
    for value in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, f32::INFINITY, 1.0, 0.0] {
        ply.extend_from_slice(&value.to_le_bytes());
    }
    ply.extend_from_slice(&[3, 0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0]);
    assert_eq!(
        try_read(Ply, &ply, &limits()).unwrap_err(),
        "model-non-finite"
    );
    assert_eq!(
        try_read(
            Obj,
            b"v 0 0 0\nv 1 0 0\nv 0 1 0\nvn nan 0 0\nf 1//1 2//1 3//1\n",
            &limits()
        )
        .unwrap_err(),
        "model-non-finite"
    );
}

#[test]
fn every_truncation_of_every_fixture_is_refused_or_allowed_by_a_cut_rule() {
    for (name, format) in [
        ("cube.binary.stl", Stl),
        ("cube.ascii.stl", Stl),
        ("cube.obj", Obj),
        ("cube.ascii.ply", Ply),
        ("cube.le.ply", Ply),
        ("cube.be.ply", Ply),
    ] {
        let bytes = fixture(name);
        for cut in 0..bytes.len() {
            let result = read_model(format, &bytes[..cut], &limits(), &Cancel::never());
            let extension = name.rsplit_once('.').unwrap().1;
            assert_cut_is_seen(extension, &bytes, cut, result.is_err());
        }
    }
}

#[test]
fn every_single_byte_flip_of_the_binary_fixtures_returns_a_result() {
    for (name, format) in [
        ("cube.binary.stl", Stl),
        ("cube.le.ply", Ply),
        ("cube.be.ply", Ply),
    ] {
        let bytes = fixture(name);
        for at in 0..bytes.len() {
            let mut flipped = bytes.clone();
            flipped[at] ^= 0xff;
            let _ = read_model(format, &flipped, &limits(), &Cancel::never());
        }
    }
}

#[test]
fn ply_headers_with_hostile_names_or_shapes_are_refused_or_damaged() {
    let long = "x".repeat(65);
    let header = |line: &str| format!("ply\nformat ascii 1.0\n{line}\nend_header\n");
    assert_eq!(
        try_read(
            Ply,
            header(&format!("element {long} 1\nproperty float x")).as_bytes(),
            &limits()
        )
        .unwrap_err(),
        "model-ply-header"
    );
    let many_elements: String = (0..33)
        .map(|i| format!("element e{i} 1\nproperty float x\n"))
        .collect();
    assert_eq!(
        try_read(Ply, header(&many_elements).as_bytes(), &limits()).unwrap_err(),
        "model-ply-header"
    );
    let many_properties: String = (0..33).map(|i| format!("property float p{i}\n")).collect();
    assert_eq!(
        try_read(
            Ply,
            header(&format!("element vertex 1\n{many_properties}")).as_bytes(),
            &limits()
        )
        .unwrap_err(),
        "model-ply-header"
    );
    for line in [
        "element vertex 1\nproperty complex x",
        "bogus",
        "property float x",
        "element vertex nope",
    ] {
        let error = try_read(Ply, header(line).as_bytes(), &limits()).unwrap_err();
        assert!(error.contains("damaged"), "{line}: {error}");
    }
    assert!(try_read(Ply, b"ply\nformat ascii 1.0\n", &limits()).is_err());
    assert!(try_read(Ply, b"not a ply\n", &limits()).is_err());
}

#[test]
fn cancellation_stops_every_reader_and_writer() {
    let always = || true;
    let cancel = Cancel::when(&always);
    for (name, format) in [
        ("cube.binary.stl", Stl),
        ("cube.obj", Obj),
        ("cube.le.ply", Ply),
    ] {
        let result = read_model(format, &fixture(name), &limits(), &cancel);
        assert!(matches!(result, Err(ModelError::Cancelled)), "{name}");
    }
    let model = read(Stl, &fixture("cube.binary.stl"));
    for format in [Stl, Obj, Ply] {
        assert!(matches!(
            write_model(&model, format, "x.mtl", &cancel),
            Err(ModelError::Cancelled)
        ));
    }
}

#[test]
fn cancellation_is_checked_every_sixty_four_thousand_elements() {
    let calls = Cell::new(0usize);
    let counting = || {
        calls.set(calls.get() + 1);
        false
    };
    let mut text = String::from("v 0 0 0\nv 1 0 0\nv 0 1 0\n");
    for _ in 0..(3 * 65_536) {
        text += "f 1 2 3\n";
    }
    read_model(Obj, text.as_bytes(), &limits(), &Cancel::when(&counting)).unwrap();
    assert!(calls.get() >= 3, "{}", calls.get());
}

#[test]
fn a_cancelled_conversion_writes_nothing_and_names_the_stage() {
    for (name, extension, to) in [
        ("cube.binary.stl", "stl", OutputFormat::Obj),
        ("cube.obj", "obj", OutputFormat::Ply),
        ("cube.le.ply", "ply", OutputFormat::Stl),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join(format!("in.{extension}"));
        std::fs::write(&input, fixture(name)).unwrap();
        let output = dir.path().join(format!("out.{}", to.extension()));
        let cancellation = ConversionCancellation::new();
        cancellation.cancel();
        let options = ConvertOptions {
            to,
            ..ConvertOptions::default()
        };
        let error = convert_with_cancellation(&input, &output, &options, &cancellation, |_| {})
            .unwrap_err();
        assert!(
            matches!(error, IqlebError::Cancelled { .. }),
            "{name}: {error}"
        );
        assert!(!output.exists());
        let leftovers: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(leftovers.len(), 1, "{name}");
    }
}
