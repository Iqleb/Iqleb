use crate::support::{assert_all_deterministic, fixture};
use iqleb_core::OutputFormat;

fn assets_are_deterministic(to: OutputFormat, names: &[&str]) {
    let inputs: Vec<_> = names.iter().map(|name| fixture(name)).collect();
    assert_all_deterministic(&inputs, to);
}

#[test]
fn ttf_writer_is_deterministic() {
    assets_are_deterministic(
        OutputFormat::Ttf,
        &["fonts/latin.fonttools.woff", "fonts/latin.fonttools.woff2"],
    );
}

#[test]
fn otf_writer_is_deterministic() {
    assets_are_deterministic(OutputFormat::Otf, &["fonts/cff.fonttools.woff2"]);
}

#[test]
fn woff_writer_is_deterministic() {
    assets_are_deterministic(OutputFormat::Woff, &["fonts/latin.ttf", "fonts/cff.otf"]);
}

#[test]
fn woff2_writer_is_deterministic() {
    assets_are_deterministic(OutputFormat::Woff2, &["fonts/latin.ttf", "fonts/cff.otf"]);
}

#[test]
fn stl_writer_is_deterministic() {
    assets_are_deterministic(
        OutputFormat::Stl,
        &["models/cube.obj", "models/cube.le.ply"],
    );
}

#[test]
fn obj_writer_is_deterministic() {
    assets_are_deterministic(
        OutputFormat::Obj,
        &["models/cube.binary.stl", "models/cube.ascii.ply"],
    );
}

#[test]
fn ply_writer_is_deterministic() {
    assets_are_deterministic(
        OutputFormat::Ply,
        &["models/cube.obj", "models/cube.ascii.stl"],
    );
}
