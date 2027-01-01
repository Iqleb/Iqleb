use crate::common;
use crate::video_audio_routes::{convert, fixture};

use common::{formats_json, run_on, stderr_of};
use serde_json::Value;

#[test]
fn a_camcorder_m2ts_converts_to_mp4_and_mkv_and_announces_the_beta_route() {
    let dir = tempfile::tempdir().unwrap();
    for to in ["mp4", "mkv"] {
        let output = dir.path().join(format!("clip.{to}"));
        let run = convert(to, &fixture("m2ts-avchd-h264-ac3.m2ts"), &output, &[]);
        assert!(run.status.success(), "{}", stderr_of(&run));
        assert!(std::fs::metadata(&output).unwrap().len() > 10_000);
        let stderr = stderr_of(&run);
        assert!(
            stderr.contains(&format!("beta route: mpegts to {to}")),
            "{stderr}"
        );
        assert!(
            stderr.contains(&format!("beta-routes.md#mpegts-to-{to}")),
            "{stderr}"
        );
    }
}

#[test]
fn a_vob_and_an_mpg_convert_and_default_to_mp4_without_to() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["vob-mpeg2-ac3.vob", "mpg-mpeg2-mp2.mpg", "ts-hevc-aac.ts"] {
        let input = common::write_file(dir.path(), name, std::fs::read(fixture(name)).unwrap());
        let run = run_on(&["convert"], &input);
        assert!(run.status.success(), "{name}: {}", stderr_of(&run));
        let expected = input.with_extension("mp4");
        assert!(expected.exists(), "{name}");
    }
}

#[test]
fn a_codec_the_target_cannot_carry_is_refused_by_name_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("clip.mov");
    let run = convert("mov", &fixture("ts-mpeg2-mp2.ts"), &output, &[]);
    assert!(!run.status.success());
    assert!(
        stderr_of(&run).contains("MOV cannot carry MPEG-2"),
        "{}",
        stderr_of(&run)
    );
    assert!(!output.exists());
}

#[test]
fn inspect_reports_the_streams_and_the_containers_they_remux_into() {
    let run = run_on(
        &["inspect", "--json"],
        fixture("ts-satellite-mpeg2-ac3-mp2.ts"),
    );
    assert!(run.status.success(), "{}", stderr_of(&run));
    let value: Value = serde_json::from_slice(&run.stdout).unwrap();
    assert_eq!(value["format"], "mpegts");
    let video = &value["video"];
    assert_eq!(video["container"], "mpeg-ts");
    let codecs: Vec<&str> = video["streams"]
        .as_array()
        .unwrap()
        .iter()
        .map(|stream| stream["codec"].as_str().unwrap())
        .collect();
    assert_eq!(codecs, ["MPEG-2 video", "AC-3", "MP2"]);
    assert_eq!(video["streams"][2]["selected"], false);
    let targets: Vec<&str> = video["remuxTargets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|target| target.as_str().unwrap())
        .collect();
    assert_eq!(targets, ["mp4", "mkv", "m4v"]);
}

#[test]
fn formats_lists_both_inputs_as_input_only_with_their_extensions() {
    let value = formats_json();
    for (name, extensions) in [
        ("mpegts", ["m2ts", "mts", "ts"]),
        ("mpegps", ["mpeg", "mpg", "vob"]),
    ] {
        let entry = value["formats"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["canonicalFormat"] == name)
            .unwrap_or_else(|| panic!("{name}"));
        assert_eq!(entry["inputOnly"], true);
        assert_eq!(entry["family"], "video");
        let listed: Vec<&str> = entry["extensions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|ext| ext.as_str().unwrap())
            .collect();
        assert_eq!(listed, extensions);
        let outputs: Vec<&str> = entry["allowedOutputs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|out| out.as_str().unwrap())
            .collect();
        assert_eq!(
            outputs,
            ["wav", "aiff", "flac", "m4a", "caf", "au", "mp4", "mov", "mkv", "3gp", "3g2", "m4v"]
        );
    }
}

#[test]
fn a_scrambled_vob_is_refused_by_name_and_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = std::fs::read(fixture("vob-mpeg2-ac3.vob")).unwrap();
    for index in 0..bytes.len() - 8 {
        if bytes[index..index + 4] == [0, 0, 1, 0xE0] {
            bytes[index + 6] |= 0x10;
        }
    }
    let input = common::write_file(dir.path(), "protected.vob", bytes);
    let output = dir.path().join("protected.mp4");
    let run = convert("mp4", &input, &output, &[]);
    assert!(!run.status.success());
    let stderr = stderr_of(&run);
    assert!(stderr.contains("DVD CSS"), "{stderr}");
    assert!(
        stderr.contains("does not remove copy protection"),
        "{stderr}"
    );
    assert!(!output.exists());
}

#[test]
fn damage_is_reported_and_fail_on_loss_refuses_it() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = std::fs::read(fixture("ts-h264-aac-adts.ts")).unwrap();
    let mut damaged = bytes[..188 * 60].to_vec();
    damaged.extend_from_slice(&bytes[188 * 61..]);
    let input = common::write_file(dir.path(), "lost.ts", damaged);
    let output = dir.path().join("lost.mp4");
    let run = convert("mp4", &input, &output, &[]);
    assert!(run.status.success(), "{}", stderr_of(&run));
    assert!(
        stderr_of(&run).contains("Skipped past damage in the source stream"),
        "{}",
        stderr_of(&run)
    );
    let strict = dir.path().join("strict.mp4");
    let run = convert("mp4", &input, &strict, &["--fail-on-loss"]);
    assert!(!run.status.success());
    assert!(
        stderr_of(&run).contains("videoStreamDamage"),
        "{}",
        stderr_of(&run)
    );
    assert!(!strict.exists());
}
