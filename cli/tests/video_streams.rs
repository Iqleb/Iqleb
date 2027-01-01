use std::path::{Path, PathBuf};

use crate::common::{
    core_fixture, inspect_json, iqleb, run_on, run_on_last, run_on_two, stderr_of, stdout_of,
};

fn fixture() -> PathBuf {
    core_fixture("video/mkv-h264-two-aac-subtitle.mkv")
}

fn streams_of(path: &Path) -> Vec<(String, String)> {
    let report = inspect_json(path);
    report["video"]["streams"]
        .as_array()
        .unwrap()
        .iter()
        .map(|stream| {
            (
                stream["kind"].as_str().unwrap().to_owned(),
                stream["codec"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn the_audio_stream_flag_copies_that_stream_and_the_report_lists_what_was_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.mp4");
    let output = run_on_two(&["convert", "--audio-stream", "2", "-o"], &out, fixture());

    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(
        stderr_of(&output).contains("stream 1 audio AAC, stream 3 subtitle"),
        "{}",
        stderr_of(&output)
    );
    assert_eq!(
        streams_of(&out),
        [
            ("video".to_owned(), "H.264".to_owned()),
            ("audio".to_owned(), "AAC".to_owned())
        ]
    );
}

#[test]
fn an_index_that_does_not_exist_refuses_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.mp4");
    let output = run_on_two(&["convert", "--video-stream", "9", "-o"], &out, fixture());

    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains("has no stream 9: it holds 4 streams, numbered from 0"),
        "{}",
        stderr_of(&output)
    );
    assert!(!out.exists());
}

#[test]
fn a_stream_of_the_wrong_kind_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let output = run_on_two(
        &["convert", "--audio-stream", "0", "-o"],
        dir.path().join("out.mp4"),
        fixture(),
    );

    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains("Stream 0 of"),
        "{}",
        stderr_of(&output)
    );
    assert!(
        stderr_of(&output).contains("is a video stream, not a audio stream")
            || stderr_of(&output).contains("is a video stream, not an audio stream"),
        "{}",
        stderr_of(&output)
    );
}

#[test]
fn the_dry_run_plan_line_names_the_selected_streams_and_matches_the_run() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.mp4");
    let planned = run_on_two(
        &["convert", "--dry-run", "--audio-stream", "2", "-o"],
        &out,
        fixture(),
    );
    let text = stdout_of(&planned);

    assert!(planned.status.success(), "{}", stderr_of(&planned));
    assert!(
        text.contains("plan: Remux to MP4 (beta): copy video stream 0 H.264 (64x48, 10 fps), copy audio stream 2 AAC (48,000 Hz, 1 channel); leave out 1 audio stream, 1 subtitle stream"),
        "{text}"
    );
    assert!(!out.exists());

    let run = run_on_two(&["convert", "--audio-stream", "2", "-o"], &out, fixture());
    assert!(run.status.success(), "{}", stderr_of(&run));
    assert_eq!(streams_of(&out).len(), 2);
}

#[test]
fn the_dry_run_plan_counts_no_private_tag_with_strip_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("camera.mkv");
    let mut bytes = std::fs::read(fixture().with_file_name("mkv-vp9-opus-chapters.mkv")).unwrap();
    let at = bytes.windows(6).position(|name| name == b"ARTIST").unwrap();
    bytes[at..at + 6].copy_from_slice(b"CAMERA");
    std::fs::write(&input, bytes).unwrap();

    for (strip, fields) in [(None, 3), (Some("--strip-metadata"), 2)] {
        let planned = iqleb()
            .args(["convert", "--dry-run"])
            .args(strip)
            .arg("-o")
            .arg(dir.path().join("out.webm"))
            .arg(&input)
            .output()
            .unwrap();
        let text = stdout_of(&planned);
        assert!(
            text.contains(&format!("and {fields} metadata fields")),
            "{text}"
        );
    }
}

#[test]
fn the_dry_run_json_carries_the_plan_line() {
    let dir = tempfile::tempdir().unwrap();
    let output = run_on_last(
        &["convert", "--dry-run", "--json", "--to", "mp4"],
        fixture(),
        &["--output-dir"],
        dir.path(),
    );
    let plan: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();

    assert!(
        plan["results"][0]["plan"]
            .as_str()
            .unwrap()
            .starts_with("Remux to MP4 (beta): copy video H.264"),
        "{plan}"
    );
}

#[test]
fn the_dry_run_refuses_what_the_run_refuses_with_the_same_words() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.webm");
    let planned = run_on_two(&["convert", "--dry-run", "-o"], &out, fixture());
    let run = run_on_two(&["convert", "-o"], &out, fixture());

    assert!(!planned.status.success());
    assert!(!run.status.success());
    let stderr = stderr_of(&run);
    let reason = stderr.trim().lines().last().unwrap();
    assert!(
        stdout_of(&planned).contains(reason),
        "{}\n{reason}",
        stdout_of(&planned)
    );
}

#[test]
fn the_dry_run_to_matroska_refuses_an_edit_list_that_the_run_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.mp4");
    let out = dir.path().join("out.mkv");
    let mut data = std::fs::read(core_fixture("video/mp4-h264-aac.mp4")).unwrap();
    let list = data.windows(4).position(|name| name == b"elst").unwrap();
    let rate = list + 20..list + 22;
    assert_eq!(data[rate.clone()], [0, 1]);
    data[rate].copy_from_slice(&[0, 2]);
    std::fs::write(&input, data).unwrap();
    let planned = run_on_two(&["convert", "--dry-run", "-o"], &out, &input);
    let run = run_on_two(&["convert", "-o"], &out, &input);

    assert_eq!(planned.status.code(), Some(1));
    assert_eq!(run.status.code(), Some(1));
    let stderr = stderr_of(&run);
    let reason = stderr.trim().lines().last().unwrap();
    assert!(reason.contains("edit list"), "{reason}");
    assert!(
        stdout_of(&planned).contains(reason),
        "{}\n{reason}",
        stdout_of(&planned)
    );
}

#[test]
fn a_stream_flag_on_a_file_that_is_not_a_video_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let csv = dir.path().join("a.csv");
    std::fs::write(&csv, "a,b\n1,2\n").unwrap();
    let output = run_on(&["convert", "--video-stream", "0", "--to", "json"], &csv);

    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains("--video-stream only applies to video input"),
        "{}",
        stderr_of(&output)
    );
}

#[test]
fn remux_targets_follow_the_container_even_when_the_extension_disagrees() {
    let dir = tempfile::tempdir().unwrap();
    let input = core_fixture("video/mp4-h264-aac-renamed.m4v");
    let report = inspect_json(&input);
    let targets = report["video"]["remuxTargets"].as_array().unwrap();
    assert!(targets.iter().any(|target| target == "m4v"));
    assert!(!targets.iter().any(|target| target == "mp4"));
    for dry in [true, false] {
        for explicit in [true, false] {
            for target in ["mp4", "m4v"] {
                let out = dir.path().join(format!("converted-{explicit}.{target}"));
                let mut args = vec!["convert"];
                if dry {
                    args.push("--dry-run");
                }
                if explicit {
                    args.extend(["--to", target]);
                }
                args.push("-o");
                let result = run_on_two(&args, &out, &input);
                let text = format!("{}{}", stdout_of(&result), stderr_of(&result));
                assert_eq!(result.status.success(), target == "m4v", "{text}");
                assert_eq!(out.exists(), !dry && target == "m4v", "{text}");
                if target == "mp4" {
                    assert!(text.contains("Converting MP4 to MP4"), "{text}");
                } else if !dry {
                    assert!(text.contains("named as M4V but holds MP4"), "{text}");
                    assert_eq!(inspect_json(&out)["video"]["container"], "m4v");
                }
            }
        }
    }
}

#[test]
fn the_default_video_destination_never_replaces_the_source() {
    let dir = tempfile::tempdir().unwrap();
    let data = std::fs::read(core_fixture("video/mp4-h264-aac.mp4")).unwrap();
    for (name, message) in [
        ("same.mp4", "already in that format"),
        ("different.mov", "Choose a different destination"),
    ] {
        let path = dir.path().join(name);
        std::fs::write(&path, &data).unwrap();
        let target = path.extension().unwrap().to_str().unwrap();
        for dry in [true, false] {
            let mut args = vec!["convert", "--to", target, "--overwrite"];
            if dry {
                args.push("--dry-run");
            }
            let run = run_on(&args, &path);
            assert!(!run.status.success());
            let text = format!("{}{}", stdout_of(&run), stderr_of(&run));
            assert!(text.contains(message), "{text}");
            assert_eq!(std::fs::read(&path).unwrap(), data);
        }
    }
}

#[test]
fn a_remux_to_the_declared_extension_keeps_the_beta_warning() {
    let dir = tempfile::tempdir().unwrap();
    let input = core_fixture("video/mp4-h264-aac-renamed.m4v");
    let out = dir.path().join("converted.m4v");
    let result = run_on_two(&["convert", "--json", "--to", "m4v", "-o"], &out, &input);
    assert!(result.status.success(), "{}", stderr_of(&result));
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["results"][0]["maturity"], "beta");
    assert!(stderr_of(&result).contains("beta route: video remuxing to m4v"));
    assert!(!stderr_of(&result).contains("#m4v-to-m4v"));
}

#[test]
fn same_video_default_path_keeps_the_json_refusal_fields() {
    let source = core_fixture("video/mp4-h264-aac.mp4");
    let output = run_on(&["convert", "--to", "mp4", "--json"], source);
    assert!(!output.status.success());
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let result = &report["results"][0];
    assert_eq!(result["errorKind"], "unsupported-conversion");
    assert_eq!(result["errorFields"]["from"], "MP4");
    assert_eq!(result["errorFields"]["to"], "MP4");
    assert_eq!(result["errorFields"]["fromFamily"], "video");
    assert_eq!(result["errorFields"]["toFamily"], "video");
}

#[test]
fn piped_video_uses_the_container_instead_of_the_declared_extension() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("out.m4v");
    let bytes = std::fs::read(core_fixture("video/mp4-h264-aac-renamed.m4v")).unwrap();
    let output = crate::common::run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "m4v",
            "--to",
            "m4v",
            "-o",
            target.to_str().unwrap(),
        ],
        bytes,
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(!streams_of(&target).is_empty());
}
