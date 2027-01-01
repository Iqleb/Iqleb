use crate::common::{iqleb, stderr_of, stdout_of, write_file};
use std::os::unix::fs::symlink;
use std::time::Duration;

#[test]
fn a_double_star_dry_run_finishes_beside_links_to_the_parent_folder() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir(dir.path().join("d")).expect("mkdir");
    write_file(&dir.path().join("d"), "a.csv", "x,y\n1,2\n");
    for name in ["up0", "up1", "up2", "up3"] {
        symlink("..", dir.path().join("d").join(name)).expect("symlink");
    }

    let mut child = iqleb()
        .current_dir(dir.path())
        .args([
            "convert",
            "d/**/*.csv",
            "--to",
            "json",
            "--dry-run",
            "--json",
        ])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("run iqleb");
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while child.try_wait().expect("wait").is_none() {
        if std::time::Instant::now() > deadline {
            child.kill().expect("kill");
            panic!("iqleb did not finish within 20 seconds");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let output = child.wait_with_output().expect("output");

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let summary: serde_json::Value = serde_json::from_str(&stdout_of(&output)).expect("json");
    let results = summary["results"].as_array().expect("results");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0]["input"], "d/a.csv");
}
