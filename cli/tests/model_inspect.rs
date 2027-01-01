use crate::common::{core_fixture, run_on};
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    core_fixture("models").join(name)
}

#[test]
fn inspect_reports_that_a_model_was_read_and_lists_no_table() {
    for name in ["cube.obj", "cube.binary.stl", "cube.le.ply"] {
        let output = run_on(&["inspect"], fixture(name));
        assert!(output.status.success(), "{name}");
        let text = String::from_utf8(output.stdout).unwrap();
        assert_eq!(text.lines().count(), 2, "{name}: {text}");
        assert!(text.contains("model:   read without error"), "{text}");
        assert!(
            !text.contains("columns:") && !text.contains("rows:"),
            "{text}"
        );
    }
}

#[test]
fn inspect_does_not_read_the_material_library() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::copy(fixture("cube.obj"), dir.path().join("cube.obj")).unwrap();
    std::fs::write(dir.path().join("cube.mtl"), vec![b'x'; 70_000]).unwrap();
    let output = run_on(&["inspect"], dir.path().join("cube.obj"));
    assert!(output.status.success());
    let convert = run_on(&["convert"], dir.path().join("cube.obj"));
    assert!(!convert.status.success());
}
