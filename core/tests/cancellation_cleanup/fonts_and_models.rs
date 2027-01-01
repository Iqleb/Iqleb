use iqleb_core::ConvertOptions;
use tempfile::TempDir;

use super::{fixture_copy, sweep_offered, Refusals};

fn check(name: &str) {
    let dir = TempDir::new().unwrap();
    let input = fixture_copy(dir.path(), name);
    let sweep = sweep_offered(&input, &ConvertOptions::default(), Refusals::Allowed);
    println!("{name}: {sweep:?}");
    assert!(
        !sweep.stopped_by_progress.is_empty(),
        "{name}: no route was stopped from its progress callback"
    );
}

#[test]
fn ttf_routes_clean_up() {
    check("fonts/latin.ttf");
}

#[test]
fn otf_routes_clean_up() {
    check("fonts/cff.otf");
}

#[test]
fn woff_routes_clean_up() {
    check("fonts/latin.fonttools.woff");
}

#[test]
fn woff2_routes_clean_up() {
    check("fonts/latin.fonttools.woff2");
}

#[test]
fn eot_routes_clean_up() {
    check("fonts/latin.eot");
}

#[test]
fn stl_routes_clean_up() {
    check("models/cube.binary.stl");
}

#[test]
fn obj_routes_clean_up() {
    check("models/plain.obj");
}

#[test]
fn ply_routes_clean_up() {
    check("models/cube.le.ply");
}
