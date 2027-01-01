use crate::common;

use common::{convert_in as run, stderr_of, stdout_of, write_file};
use serde_json::Value;
use std::path::Path;
use std::process::Output;

pub(crate) fn assert_plan_agrees_with_run(dir: &Path, args: &[&str]) {
    let planned = run(dir, &[args, &["--dry-run", "--json"]].concat());
    let real = run(dir, &[args, &["--json"]].concat());
    assert_eq!(
        real.status.code(),
        Some(1),
        "{args:?}: {}",
        stdout_of(&real)
    );
    assert_eq!(
        planned.status.code(),
        Some(1),
        "{args:?}: {}",
        stdout_of(&planned)
    );
    let errors = |output: &Output| -> Vec<String> {
        let document: Value = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|error| panic!("{args:?}: {error}: {}", stderr_of(output)));
        document["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|result| result["error"].as_str().unwrap_or("none").to_owned())
            .collect()
    };
    let (planned, real) = (errors(&planned), errors(&real));
    assert_eq!(planned.len(), real.len(), "{args:?}");
    for (planned, real) in planned.iter().zip(&real) {
        assert!(
            real.ends_with(planned.as_str()),
            "{args:?}: planned {planned:?}, real {real:?}"
        );
    }
}

fn assert_converts(dir: &Path, args: &[&str]) {
    for extra in [&["--dry-run"][..], &[]] {
        let output = run(dir, &[args, extra].concat());
        assert!(
            output.status.success(),
            "{args:?} {extra:?}: {}",
            stderr_of(&output)
        );
    }
}

#[test]
fn an_archive_level_its_format_does_not_take_is_refused_by_the_plan() {
    let dir = tempfile::tempdir().unwrap();
    crate::archive_routes::tar_with(dir.path(), "a.tar", &[("a.txt", b"alpha")]);
    for args in [
        &["a.tar", "--to", "tar.gz", "--archive-level", "15"][..],
        &["a.tar", "--to", "tar.bz2", "--archive-level", "0"],
        &["a.tar", "--to", "tar", "--archive-level", "5"],
    ] {
        assert_plan_agrees_with_run(dir.path(), args);
    }
    assert_converts(
        dir.path(),
        &["a.tar", "--to", "tar.zst", "--archive-level", "15"],
    );
    write_file(dir.path(), "a.csv", "a,b\n1,2\n");
    assert_converts(
        dir.path(),
        &["a.csv", "--to", "json", "--archive-level", "15"],
    );
}

#[test]
fn a_slide_resolution_off_a_deck_image_is_refused_by_the_plan() {
    let dir = tempfile::tempdir().unwrap();
    crate::images_support::animated_gif(dir.path(), "an.gif");
    write_file(dir.path(), "a.csv", "a,b\n1,2\n");
    for args in [
        &["a.csv", "--to", "json", "--dpi", "100"][..],
        &["an.gif", "--to", "png", "--page", "0", "--dpi", "100"],
        &["an.gif", "--to", "png", "--page", "all", "--dpi", "100"],
        &["an.gif", "a.csv", "--dpi", "100"],
    ] {
        assert_plan_agrees_with_run(dir.path(), args);
    }
}

#[test]
fn audio_settings_the_codec_does_not_have_are_refused_by_the_plan() {
    let dir = tempfile::tempdir().unwrap();
    crate::audio_routes::pcm_wav(dir.path(), "w.wav");
    for args in [
        &["w.wav", "--audio-quality", "high"][..],
        &["w.wav", "--bitrate", "100"],
        &["w.wav", "--to", "aiff", "--bitrate", "100"],
        &["w.wav", "--sample-rate", "700000"],
    ] {
        assert_plan_agrees_with_run(dir.path(), args);
    }
    assert_converts(dir.path(), &["w.wav", "--sample-rate", "22050"]);
}
