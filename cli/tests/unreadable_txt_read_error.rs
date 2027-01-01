use crate::common::{convert_in as convert, run_with_stdin, stderr_of, stdout_of, write_file};
use std::path::Path;
use std::process::Output;

const PROSE: &str = "hello world\nsecond line\n";
const DOCUMENT_TARGETS: [&str; 3] = ["docx", "md", "plain-text"];

fn utf16_without_bom() -> Vec<u8> {
    PROSE.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn unreadable_files(dir: &Path) -> [&'static str; 3] {
    write_file(dir, "u16.txt", utf16_without_bom());
    write_file(dir, "notgz.txt.gz", PROSE);
    write_file(dir, "other.txt.gz", b"BZh91AY&SY\0\0\0\0");
    ["u16.txt", "notgz.txt.gz", "other.txt.gz"]
}

fn tabular_error(dir: &Path, name: &str) -> String {
    let output = convert(dir, &[name, "--to", "jsonl", "-o", "-"]);
    assert!(!output.status.success());
    stderr_of(&output)
}

fn assert_read_error(output: &Output, expected: &str) {
    let stderr = stderr_of(output);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(!stderr.contains("isn't supported"), "{stderr}");
    assert_eq!(stderr.trim_end(), expected.trim_end());
}

#[test]
fn single_file_reports_the_read_error_for_every_document_target() {
    let dir = tempfile::tempdir().unwrap();
    for name in unreadable_files(dir.path()) {
        let expected = tabular_error(dir.path(), name);
        for target in DOCUMENT_TARGETS {
            let output = convert(
                dir.path(),
                &[name, "--to", target, "-o", "out.bin", "--overwrite"],
            );
            assert_read_error(&output, &expected);
            assert!(!dir.path().join("out.bin").exists());
        }
    }
}

#[test]
fn output_extension_selects_the_document_target_the_same_way() {
    let dir = tempfile::tempdir().unwrap();
    for name in unreadable_files(dir.path()) {
        let expected = tabular_error(dir.path(), name);
        let output = convert(dir.path(), &[name, "-o", "out.docx"]);
        assert_read_error(&output, &expected);
    }
}

#[test]
fn stdout_route_reports_the_read_error() {
    let dir = tempfile::tempdir().unwrap();
    for name in unreadable_files(dir.path()) {
        let expected = tabular_error(dir.path(), name);
        for target in ["md", "docx"] {
            let output = convert(dir.path(), &[name, "--to", target, "-o", "-"]);
            assert_read_error(&output, &expected);
        }
    }
}

#[test]
fn json_mode_reports_the_read_error() {
    let dir = tempfile::tempdir().unwrap();
    for name in unreadable_files(dir.path()) {
        let tabular = convert(dir.path(), &[name, "--to", "jsonl", "--json"]);
        let document = convert(dir.path(), &[name, "--to", "docx", "--json"]);
        assert_eq!(document.status.code(), tabular.status.code());
        let error = |output: &Output| {
            let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            value["results"][0]["error"].as_str().unwrap().to_string()
        };
        assert_eq!(error(&document), error(&tabular));
    }
}

#[test]
fn dry_run_plan_reports_the_read_error_the_real_run_gives() {
    let dir = tempfile::tempdir().unwrap();
    for name in unreadable_files(dir.path()) {
        let real = convert(dir.path(), &[name, "--to", "docx", "-o", "out.docx"]);
        let plan = convert(
            dir.path(),
            &[name, "--to", "docx", "-o", "out.docx", "--dry-run"],
        );
        let first_line = stderr_of(&real).lines().next().unwrap().to_string();
        let planned = format!("{}{}", stdout_of(&plan), stderr_of(&plan));
        assert!(planned.contains(&first_line), "{planned}");
        assert!(!planned.contains("isn't supported"), "{planned}");
        assert_eq!(plan.status.code(), real.status.code());
    }
}

#[test]
fn batch_and_output_dir_report_the_read_error_per_file() {
    let dir = tempfile::tempdir().unwrap();
    let names = unreadable_files(dir.path());
    write_file(dir.path(), "ok.txt", PROSE);
    for extra in [&[][..], &["--output-dir", "out"][..]] {
        let mut args = vec!["--to", "docx"];
        args.extend(extra);
        args.extend(names);
        let output = convert(dir.path(), &args);
        let stderr = stderr_of(&output);
        assert_eq!(output.status.code(), Some(1), "{stderr}");
        assert!(!stderr.contains("isn't supported"), "{stderr}");
        for name in names {
            let expected = tabular_error(dir.path(), name);
            assert!(
                stderr.contains(expected.lines().next().unwrap()),
                "{stderr}"
            );
        }
        let dry = convert(dir.path(), &[args.as_slice(), &["--dry-run"]].concat());
        let planned = format!("{}{}", stdout_of(&dry), stderr_of(&dry));
        assert!(!planned.contains("isn't supported"), "{planned}");
    }
}

#[test]
fn standard_input_reports_the_read_error() {
    let utf16 = utf16_without_bom();
    let expected = run_with_stdin(
        &["convert", "-", "--from", "txt", "--to", "jsonl", "-o", "-"],
        &utf16,
    );
    assert!(!expected.status.success());
    for target in DOCUMENT_TARGETS {
        let output = run_with_stdin(
            &["convert", "-", "--from", "txt", "--to", target, "-o", "-"],
            &utf16,
        );
        assert_read_error(&output, &stderr_of(&expected));
    }
}

#[test]
fn matrix_refusals_stay_for_classified_files() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "table.txt", "a,b\n1,2\n3,4\n");
    let output = convert(dir.path(), &["table.txt", "--to", "docx", "-o", "out.docx"]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    write_file(dir.path(), "table.csv", "a,b\n1,2\n");
    let output = convert(dir.path(), &["table.csv", "--to", "docx", "-o", "out.docx"]);
    assert!(stderr_of(&output).contains("isn't supported"));
}

#[test]
fn a_directory_named_like_a_text_file_keeps_its_refusal() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("x.txt")).unwrap();
    let tabular = convert(dir.path(), &["x.txt", "--to", "jsonl", "-o", "-"]);
    let document = convert(dir.path(), &["x.txt", "--to", "docx", "-o", "out.docx"]);
    assert!(!document.status.success());
    assert_eq!(document.status.code(), tabular.status.code());
    assert_eq!(stderr_of(&document), stderr_of(&tabular));
}

#[cfg(unix)]
#[test]
fn a_permission_denied_text_file_reports_the_read_error() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let name = write_file(dir.path(), "locked.txt", PROSE);
    std::fs::set_permissions(&name, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&name).is_ok() {
        return;
    }
    let expected = tabular_error(dir.path(), "locked.txt");
    let output = convert(
        dir.path(),
        &["locked.txt", "--to", "docx", "-o", "out.docx"],
    );
    assert_read_error(&output, &expected);
}

#[test]
fn without_a_document_target_the_failure_keeps_its_planned_output() {
    let dir = tempfile::tempdir().unwrap();
    for name in unreadable_files(dir.path()) {
        let output = convert(dir.path(), &[name, "--json"]);
        let stdout = stdout_of(&output);
        assert_eq!(output.status.code(), Some(1), "{stdout}");
        assert!(stdout.contains("\"output\""), "{stdout}");
    }
}
