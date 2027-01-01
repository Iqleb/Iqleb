use super::support::{fixture_path, stl_binary};

#[test]
fn a_valid_model_inspects_and_a_broken_one_is_an_error() {
    for name in ["cube.binary.stl", "cube.obj", "cube.le.ply"] {
        assert!(
            iqleb_core::inspect(&fixture_path(name), None).is_ok(),
            "{name}"
        );
    }
    let dir = tempfile::tempdir().unwrap();
    let broken = dir.path().join("broken.stl");
    let mut bytes = stl_binary(2, 2);
    bytes.truncate(bytes.len() - 7);
    std::fs::write(&broken, bytes).unwrap();
    assert!(iqleb_core::inspect(&broken, None).is_err());
    let empty = dir.path().join("empty.obj");
    std::fs::write(&empty, b"v 0 0 0\n").unwrap();
    assert!(iqleb_core::inspect(&empty, None).is_err());
}
