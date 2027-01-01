use crate::common;

use crate::dry_run_option_refusals::assert_plan_agrees_with_run;
use common::{convert_in, stderr_of, write_file};
use std::path::Path;

fn convert(dir: &Path, args: &[&str]) {
    let output = convert_in(dir, args);
    assert!(output.status.success(), "{args:?}: {}", stderr_of(&output));
}

fn planned_and_converted(dir: &Path, args: &[&str]) {
    convert(dir, &[args, &["--dry-run"]].concat());
    convert(dir, args);
}

#[test]
fn the_same_archive_again_is_refused_by_the_plan() {
    let dir = tempfile::tempdir().unwrap();
    crate::archive_routes::tar_with(dir.path(), "a.tar", &[("a.txt", b"alpha")]);
    for to in ["zip", "tar.gz", "7z"] {
        convert(dir.path(), &["a.tar", "--to", to]);
    }
    for args in [
        &["a.zip", "--to", "zip", "--output-dir", "out"][..],
        &["a.zip", "-o", "again.zip"],
        &["a.tar.gz", "--to", "tar.gz", "-o", "again.tar.gz"],
        &["a.7z", "--to", "7z", "-o", "again.7z"],
        &["a.tar", "--to", "tar", "-o", "again.tar"],
    ] {
        assert_plan_agrees_with_run(dir.path(), args);
    }
    planned_and_converted(
        dir.path(),
        &["a.zip", "-o", "small.zip", "--archive-level", "9"],
    );
}

#[test]
fn the_plan_goes_by_the_archive_a_misnamed_file_holds() {
    let dir = tempfile::tempdir().unwrap();
    crate::archive_routes::tar_with(dir.path(), "tar.zip", &[("a.txt", b"alpha")]);
    planned_and_converted(dir.path(), &["tar.zip", "-o", "real.zip"]);
    assert_plan_agrees_with_run(dir.path(), &["tar.zip", "--to", "tar", "-o", "b.tar"]);
}

#[test]
fn microdvd_output_without_a_frame_rate_is_refused_by_the_plan() {
    let dir = tempfile::tempdir().unwrap();
    write_file(
        dir.path(),
        "c.srt",
        "1\n00:00:01,000 --> 00:00:02,000\nhi\n",
    );
    write_file(
        dir.path(),
        "d.vtt",
        "WEBVTT\n\n00:01.000 --> 00:02.000\nhi\n",
    );
    write_file(dir.path(), "e.sub", "{1}{1}25\n{25}{50}hi\n");
    for args in [
        &["c.srt", "--to", "microdvd"][..],
        &["d.vtt", "--to", "microdvd"],
        &["c.srt", "d.vtt", "--to", "microdvd"],
        &["e.sub", "--to", "microdvd", "-o", "f.sub"],
    ] {
        assert_plan_agrees_with_run(dir.path(), args);
    }
    planned_and_converted(
        dir.path(),
        &["c.srt", "--to", "microdvd", "--frame-rate", "25"],
    );
}
