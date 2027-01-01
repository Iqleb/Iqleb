use std::path::{Path, PathBuf};

use crate::common::{iqleb, stderr_of, stdout_of};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("core")
        .join("tests")
        .join("fixtures")
        .join("captions")
        .join(name)
}

fn convert(args: &[&str], input: &Path, output: &Path) -> std::process::Output {
    iqleb()
        .arg("convert")
        .args(args)
        .arg("-o")
        .arg(output)
        .arg(input)
        .output()
        .unwrap()
}

#[test]
fn inspect_names_the_command_that_takes_the_frame_rate() {
    let output = iqleb()
        .arg("inspect")
        .arg(fixture("no-rate.sub"))
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains("('iqleb convert --frame-rate 23.976' on the command line)"),
        "{}",
        stderr_of(&output)
    );
}

#[test]
fn a_missing_frame_rate_is_not_worded_as_a_fault_of_the_input() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("out.sub");
    for args in [
        &["--to", "microdvd"][..],
        &["--to", "microdvd", "--dry-run"],
    ] {
        let refused = convert(args, &fixture("youtube.sbv"), &sub);
        let said = format!("{}{}", stdout_of(&refused), stderr_of(&refused));
        assert!(
            said.contains("Failed while writing")
                && said.contains("writing MicroDVD needs a frame rate"),
            "{said}"
        );
        assert!(!said.contains("isn't valid"), "{said}");
    }
}

#[test]
fn a_time_the_target_cannot_hold_is_not_worded_as_a_fault_of_the_input() {
    let dir = tempfile::tempdir().unwrap();
    let late = dir.path().join("late.sbv");
    std::fs::write(&late, "100:00:00.000,100:00:01.000\nLate\n").unwrap();
    for name in ["late.srt", "late.ass"] {
        let refused = convert(&[], &late, &dir.path().join(name));
        let said = stderr_of(&refused);
        assert!(!refused.status.success(), "{name}");
        assert!(said.contains("Failed while writing"), "{said}");
        assert!(!said.contains("isn't valid"), "{said}");
    }
}
