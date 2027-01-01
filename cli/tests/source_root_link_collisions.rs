use crate::common;

use common::{iqleb, stderr_of, write_file};
use std::path::Path;

fn deeper_collision_run(root: &Path, dry_run: bool) -> std::process::Output {
    let source = root.join("src");
    std::fs::create_dir_all(source.join("a/sub")).unwrap();
    std::fs::create_dir_all(source.join("b/sub")).unwrap();
    let first = write_file(&source.join("a/sub"), "x.csv", "a,b\n1,2\n");
    let second = write_file(&source.join("b/sub"), "x.csv", "a,b\n3,4\n");
    let out = root.join("out");
    std::fs::create_dir_all(out.join("b")).unwrap();
    std::os::unix::fs::symlink("b", out.join("a")).unwrap();
    let mut command = iqleb();
    command
        .arg("convert")
        .arg(&first)
        .arg(&second)
        .arg("--source-root")
        .arg(&source)
        .arg("--output-dir")
        .arg(&out)
        .arg("--to")
        .arg("json");
    if dry_run {
        command.arg("--dry-run");
    }
    command.output().unwrap()
}

#[test]
fn a_link_reached_through_a_missing_sub_folder_is_refused_before_converting() {
    let dir = tempfile::tempdir().unwrap();
    let result = deeper_collision_run(dir.path(), false);
    assert!(!result.status.success());
    assert!(
        stderr_of(&result).contains("would both write"),
        "{}",
        stderr_of(&result)
    );
    assert!(!dir.path().join("out/b/sub").exists());
}

#[test]
fn a_dry_run_reports_the_same_collision() {
    let dir = tempfile::tempdir().unwrap();
    let result = deeper_collision_run(dir.path(), true);
    assert!(!result.status.success());
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert!(stdout.contains("would both write"), "{stdout}");
    assert!(stdout.contains("0 would convert"), "{stdout}");
}
