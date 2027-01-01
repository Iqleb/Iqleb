use crate::common::{run_with_stdin_env, stderr_of};
use std::path::Path;

const OBJ: &str = "mtllib parts.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nusemtl red\nf 1 2 3\n";
const LIBRARY: &str = "newmtl red\nKd 1 0 0\nKs 1 1 1\n";
const NOT_FOUND: &str = "material library that was not found";

fn piped(temp: &Path) -> String {
    let folder = temp.to_str().expect("utf-8 path");
    let output = temp.join("out.stl");
    let out = run_with_stdin_env(
        &[
            "convert",
            "-",
            "--from",
            "obj",
            "-o",
            output.to_str().unwrap(),
        ],
        &[("TMPDIR", folder), ("TMP", folder), ("TEMP", folder)],
        OBJ,
    );
    let text = stderr_of(&out);
    assert!(out.status.success(), "{text}");
    assert!(output.exists());
    text
}

#[test]
fn a_material_library_in_the_temporary_folder_is_not_opened_for_standard_input() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("parts.mtl"), LIBRARY).unwrap();
    let text = piped(dir.path());
    assert!(text.contains(NOT_FOUND), "{text}");
    assert!(!text.contains("material properties"), "{text}");
}

#[test]
fn a_model_given_as_a_path_still_reads_the_library_beside_it() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("parts.mtl"), LIBRARY).unwrap();
    let input = dir.path().join("part.obj");
    std::fs::write(&input, OBJ).unwrap();
    let out = crate::common::iqleb()
        .args(["convert", "-o"])
        .arg(dir.path().join("out.stl"))
        .arg(&input)
        .output()
        .unwrap();
    let text = stderr_of(&out);
    assert!(out.status.success(), "{text}");
    assert!(!text.contains(NOT_FOUND), "{text}");
}

#[test]
fn models_converted_together_still_read_the_library_beside_them() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("parts.mtl"), LIBRARY).unwrap();
    let inputs = ["a.obj", "b.obj"].map(|name| dir.path().join(name));
    for input in &inputs {
        std::fs::write(input, OBJ).unwrap();
    }
    let out = crate::common::iqleb()
        .args(["convert", "--to", "stl", "--output-dir"])
        .arg(dir.path().join("out"))
        .args(&inputs)
        .output()
        .unwrap();
    let text = stderr_of(&out);
    assert!(out.status.success(), "{text}");
    assert!(text.contains("material properties"), "{text}");
    assert!(!text.contains(NOT_FOUND), "{text}");
}
