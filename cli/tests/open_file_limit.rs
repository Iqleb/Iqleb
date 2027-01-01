#![cfg(target_os = "linux")]

use crate::common;

use common::{iqleb, outputs_named, stderr_of};
use rust_xlsxwriter::Workbook;
use std::path::Path;
use std::process::Command;

fn write_workbooks(dir: &Path, count: usize) {
    for index in 0..count {
        let mut workbook = Workbook::new();
        let first = workbook.add_worksheet().set_name("a").unwrap();
        first.write_string(0, 0, "id").unwrap();
        first.write_number(1, 0, index as f64).unwrap();
        let second = workbook.add_worksheet().set_name("b").unwrap();
        second.write_string(0, 0, "id").unwrap();
        workbook
            .save(dir.join(format!("w{index:02}.xlsx")))
            .unwrap();
    }
}

fn limited(limit: u32) -> Command {
    let mut command = Command::new("sh");
    command
        .args([
            "-c",
            "exec 3>&- 4>&- 5>&- 6>&- 7>&- 8>&- 9>&-; ulimit -n \"$0\" && exec \"$@\"",
            &limit.to_string(),
        ])
        .arg(iqleb().get_program());
    command
}

fn under_limit(limit: u32, jobs: &str, extra: &[&str]) -> Command {
    let mut command = limited(limit);
    command.args(["convert", "--jobs", jobs]).args(extra);
    command
}

#[test]
fn sheet_all_over_many_workbooks_converts_under_a_low_open_file_limit() {
    let dir = tempfile::tempdir().unwrap();
    write_workbooks(dir.path(), 70);
    let names: Vec<String> = (0..70).map(|index| format!("w{index:02}.xlsx")).collect();
    for (limit, jobs) in [(64, "1"), (20, "1"), (64, "16")] {
        let output = under_limit(limit, jobs, &["--sheet", "all"])
            .args(&names)
            .current_dir(dir.path())
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "limit {limit} jobs {jobs}: {}",
            stderr_of(&output)
        );
        let written = outputs_named(dir.path(), "parquet");
        assert_eq!(written.len(), 140, "limit {limit} jobs {jobs}");
        for name in written {
            std::fs::remove_file(dir.path().join(name)).unwrap();
        }
    }
}

#[test]
fn an_exhausted_descriptor_limit_is_worded_as_the_open_file_limit() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.csv"), "id\n1\n").unwrap();
    let output = under_limit(4, "1", &["a.csv"])
        .current_dir(dir.path())
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    let stderr = stderr_of(&output);
    assert!(!output.status.success());
    assert!(stderr.contains("Too many open files"), "{stderr}");
    assert!(stderr.contains("`ulimit -n`"), "{stderr}");
    assert!(stderr.contains("--jobs"), "{stderr}");
    assert!(
        !stderr.contains("Choose another output directory"),
        "{stderr}"
    );
}

#[test]
fn an_input_that_hits_the_open_file_limit_gets_the_same_advice() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.csv"), "id\n1\n").unwrap();
    let made = iqleb()
        .args(["convert", "a.csv", "--to", "parquet"])
        .current_dir(dir.path())
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(made.status.success(), "{}", stderr_of(&made));
    std::fs::remove_file(dir.path().join("a.csv")).unwrap();
    for limit in [4, 6] {
        let output = under_limit(limit, "1", &["a.parquet", "--to", "csv"])
            .current_dir(dir.path())
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        let stderr = stderr_of(&output);
        assert!(!output.status.success(), "limit {limit}");
        assert!(
            stderr.starts_with("Could not read 'a.parquet': Too many open files"),
            "limit {limit}: {stderr}"
        );
        assert!(stderr.contains("`ulimit -n`"), "limit {limit}: {stderr}");
        assert!(!stderr.contains("External"), "limit {limit}: {stderr}");
        assert!(!stderr.contains("isn't valid"), "limit {limit}: {stderr}");
    }
    let json = under_limit(4, "1", &["a.parquet", "--to", "csv", "--json"])
        .current_dir(dir.path())
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&json.stdout);
    assert!(text.contains("\"errorKind\": \"io\""), "{text}");
    assert!(
        text.contains("\"detailTag\": \"input-open-file-limit\""),
        "{text}"
    );
}

#[test]
fn an_orc_stripe_read_that_hits_the_open_file_limit_gets_the_advice() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../core/tests/fixtures/orc-type-changes/multi-stripe.orc");
    let dir = tempfile::tempdir().unwrap();
    let output = under_limit(6, "1", &["--to", "csv"])
        .arg(&fixture)
        .current_dir(dir.path())
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    let stderr = stderr_of(&output);
    assert!(!output.status.success());
    assert!(stderr.contains("Too many open files"), "{stderr}");
    assert!(stderr.contains("`ulimit -n`"), "{stderr}");
}

#[test]
fn a_zip_workbook_that_hits_the_open_file_limit_is_not_called_empty() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures");
    for fixture in ["people.ods", "chart-sheets/charted.xlsb"] {
        let output = limited(4)
            .arg("inspect")
            .arg(fixtures.join(fixture))
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        let stderr = stderr_of(&output);
        assert!(!output.status.success(), "{fixture}");
        assert!(!stderr.contains("holds no workbook"), "{fixture}: {stderr}");
        assert!(stderr.contains("`ulimit -n`"), "{fixture}: {stderr}");
    }
}

#[test]
fn a_markdown_to_docx_write_that_hits_the_open_file_limit_gets_the_output_advice() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("t.md"), "# T\n\nhello\n").unwrap();
    for limit in [4, 5] {
        let output = under_limit(limit, "1", &["t.md", "--to", "docx", "--json"])
            .current_dir(dir.path())
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(!output.status.success(), "limit {limit}: {text}");
        assert!(
            text.contains("\"detailTag\": \"output-open-file-limit\""),
            "limit {limit}: {text}"
        );
        assert!(!text.contains("document-refused"), "limit {limit}: {text}");
    }
}
