use serde_json::Value;

use crate::common::{iqleb, stderr_of};

#[test]
fn a_missing_input_for_an_addon_target_is_not_planned_as_another_format() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("gone.flac"), "mine").unwrap();
    let run = |more: &[&str]| {
        iqleb()
            .current_dir(folder.path())
            .args(["convert", "gone.wav", "--to", "mp3", "--skip-existing"])
            .args(more)
            .output()
            .unwrap()
    };
    let output = run(&["--json"]);
    assert_eq!(output.status.code(), Some(1));
    let summary: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(summary["results"][0]["errorKind"], "io");
    let planned = run(&["--dry-run"]);
    assert_eq!(planned.status.code(), Some(1));
    let said = String::from_utf8(planned.stdout.clone()).unwrap() + &stderr_of(&planned);
    assert!(!said.contains("flac"), "{said}");
}

#[test]
fn the_format_is_refused_before_the_source_root() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir(folder.path().join("in")).unwrap();
    std::fs::write(folder.path().join("other.xyz"), "x").unwrap();
    let results = |input: &str| {
        let output = iqleb()
            .current_dir(folder.path())
            .args([
                "convert",
                input,
                "--source-root",
                "in",
                "--output-dir",
                "out",
            ])
            .arg("--json")
            .output()
            .unwrap();
        let summary: Value = serde_json::from_slice(&output.stdout).unwrap();
        summary["results"][0].clone()
    };
    assert_eq!(results("in/gone.xyz")["errorKind"], "io");
    let error = results("other.xyz")["error"].to_string();
    assert!(error.contains("extension"), "{error}");
}
