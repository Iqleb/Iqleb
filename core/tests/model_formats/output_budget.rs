use iqleb_core::OutputFormat;
use std::process::Command;

use super::support::{convert_file, fixture_path, ply_binary};

const CHILD: &str = "IQLEB_MODEL_BUDGET_CHILD";

fn in_child_with_budget(budget_mb: u64) -> bool {
    if std::env::var(CHILD).is_ok() {
        return true;
    }
    let name = std::thread::current().name().unwrap().to_string();
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &name, "--include-ignored", "--nocapture"])
        .env(CHILD, "1")
        .env("IQLEB_MEMORY_BUDGET_MB", budget_mb.to_string())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "child with a {budget_mb} MiB budget failed ({:?}):\n{}{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    false
}

fn tiny_ply(vertices: u32) -> Vec<u8> {
    let mut body = Vec::new();
    for _ in 0..vertices * 3 {
        body.extend_from_slice(&(-f32::MIN_POSITIVE).to_le_bytes());
    }
    body.push(3);
    for index in 0..3i32 {
        body.extend_from_slice(&index.to_le_bytes());
    }
    ply_binary(vertices, 1, &body)
}

#[test]
fn extreme_coordinates_written_as_obj_are_refused_under_a_small_budget() {
    if !in_child_with_budget(128) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("tiny.ply");
    std::fs::write(&input, tiny_ply(300_000)).unwrap();
    let error = convert_file(&input, dir.path(), OutputFormat::Obj).unwrap_err();
    assert_eq!(error.kind(), "model-refused");
    assert!(error
        .fields()
        .contains(&("refusal", "model-output-bytes".to_owned())));
}

#[test]
fn a_normal_model_is_still_written_under_the_same_budget() {
    if !in_child_with_budget(128) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let (output, _) =
        convert_file(&fixture_path("cube.obj"), dir.path(), OutputFormat::Ply).unwrap();
    assert!(output.exists());
    let input = dir.path().join("small.ply");
    std::fs::write(&input, tiny_ply(300)).unwrap();
    let (output, _) = convert_file(&input, dir.path(), OutputFormat::Obj).unwrap();
    assert!(output.exists());
}
