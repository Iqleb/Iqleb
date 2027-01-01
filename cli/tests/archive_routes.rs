use crate::common;

use common::{iqleb, run_between, run_on, run_on_two, stderr_of};
use serde_json::Value;

pub(crate) fn tar_with(
    dir: &std::path::Path,
    name: &str,
    entries: &[(&str, &[u8])],
) -> std::path::PathBuf {
    let mut file = Vec::new();
    for (entry, body) in entries {
        let mut block = [0_u8; 512];
        block[..entry.len()].copy_from_slice(entry.as_bytes());
        block[100..108].copy_from_slice(b"0000644\0");
        block[108..116].copy_from_slice(b"0001750\0");
        block[116..124].copy_from_slice(b"0001750\0");
        block[124..136].copy_from_slice(format!("{:011o}\0", body.len()).as_bytes());
        block[136..148].copy_from_slice(b"13727562000\0");
        block[156] = b'0';
        block[257..263].copy_from_slice(b"ustar\0");
        block[263..265].copy_from_slice(b"00");
        block[148..156].fill(b' ');
        let sum: u32 = block.iter().map(|byte| u32::from(*byte)).sum();
        block[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        file.extend_from_slice(&block);
        file.extend_from_slice(body);
        file.resize(file.len().div_ceil(512) * 512, 0);
    }
    file.extend([0; 1024]);
    common::write_file(dir, name, file)
}

pub(crate) fn json(args: &[&str], input: &std::path::Path) -> (bool, Value) {
    let output = run_between(args, input, &["--json"]);
    let value = serde_json::from_slice(&output.stdout).unwrap_or(Value::Null);
    (output.status.success(), value)
}

#[test]
fn a_tar_repacks_to_zip_and_tar_gz_with_default_names_and_counted_losses() {
    let dir = tempfile::tempdir().unwrap();
    let input = tar_with(
        dir.path(),
        "backup.tar",
        &[("a.txt", b"alpha"), ("b/c.txt", b"gamma")],
    );
    let (ok, value) = json(&["convert", "--to", "zip"], &input);
    assert!(ok, "{value}");
    let result = &value["results"][0];
    assert_eq!(
        result["output"],
        dir.path().join("backup.zip").display().to_string()
    );
    assert!(result.get("rows").is_none(), "{result}");
    assert!(
        result["notes"][0]
            .as_str()
            .unwrap()
            .contains("owner and group of 2 entries"),
        "{result}"
    );
    let output = run_on(&["convert", "--to", "tar.gz"], &input);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let line = String::from_utf8(output.stdout).unwrap();
    assert!(line.trim_end().ends_with("backup.tar.gz"), "{line}");
    let tgz = dir.path().join("backup.tar.gz");
    let back = dir.path().join("back.tar");
    let output = run_on_two(&["convert", "--to", "tar", "-o"], &back, &tgz);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let back = std::fs::read(&back).unwrap();
    let input = std::fs::read(&input).unwrap();
    assert_eq!(back.len(), input.len());
    for at in [0, 512, 1024, 1536] {
        assert!(back[at..at + 148] == input[at..at + 148], "block at {at}");
    }
}

#[test]
fn same_format_repacking_needs_an_archive_level() {
    let dir = tempfile::tempdir().unwrap();
    let input = tar_with(dir.path(), "data.tar", &[("a.txt", b"alpha")]);
    let zip = dir.path().join("data.zip");
    let output = run_on(&["convert", "--to", "zip"], &input);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let again = dir.path().join("again.zip");
    let output_arg = again.display().to_string();
    let (ok, value) = json(&["convert", "--to", "zip", "-o", &output_arg], &zip);
    assert!(!ok);
    assert_eq!(value["results"][0]["errorKind"], "archive-refused");
    assert_eq!(
        value["results"][0]["errorFields"]["refusal"],
        "archive-same-format"
    );
    let (ok, value) = json(
        &[
            "convert",
            "--to",
            "zip",
            "--archive-level",
            "0",
            "-o",
            &output_arg,
        ],
        &zip,
    );
    assert!(ok, "{value}");
    assert!(again.is_file());
}

#[test]
fn inspect_reports_entries_and_methods() {
    let dir = tempfile::tempdir().unwrap();
    let input = tar_with(dir.path(), "data.tar", &[("top/a.txt", b"alpha")]);
    let output = run_on(&["inspect"], &input);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("format:  TAR archive"), "{text}");
    assert!(text.contains("entries: 1 (1 files"), "{text}");
    assert!(text.contains("top:     top"), "{text}");
}

#[test]
fn a_misnamed_cabinet_or_disk_image_is_refused_with_its_real_name() {
    let dir = tempfile::tempdir().unwrap();
    for (fixture, name, format, advice) in [
        ("cab/stored.cab", "setup.zip", "CAB", "rename it to .cab"),
        ("iso/plain.iso", "disc.tar", "ISO", "rename it to .iso"),
    ] {
        let bytes = std::fs::read(format!("../core/tests/fixtures/{fixture}")).unwrap();
        let input = common::write_file(dir.path(), name, bytes);
        for args in [&["convert", "--to", "7z"][..], &["convert"], &["inspect"]] {
            let output = run_on(args, &input);
            let line = stderr_of(&output);
            assert!(!output.status.success(), "{args:?}");
            assert!(
                line.contains(&format!("holds {format} data; {advice}")),
                "{line}"
            );
        }
    }
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[test]
fn a_cabinet_piped_in_as_a_zip_is_refused_with_the_right_from_value() {
    let dir = tempfile::tempdir().unwrap();
    let output = iqleb()
        .args(["convert", "-", "--from", "zip", "--to", "7z", "-o"])
        .arg(dir.path().join("out.7z"))
        .stdin(std::fs::File::open("../core/tests/fixtures/cab/stored.cab").unwrap())
        .output()
        .unwrap();
    let line = stderr_of(&output);
    assert!(!output.status.success());
    assert!(line.contains("holds CAB data; pass --from cab"), "{line}");
}
