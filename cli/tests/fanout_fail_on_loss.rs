use crate::common;

use common::{iqleb, stderr_of, stdout_of, write_file};
use std::path::Path;
use std::process::Output;

const MESSAGE: &str = "From a@b Mon Jan  1 00:00:00 2024
From: a@b
To: c@d
Subject: contract
MIME-Version: 1.0
Content-Type: multipart/mixed; boundary=\"part\"

--part
Content-Type: text/plain

hello
--part
Content-Type: application/pdf
Content-Disposition: attachment; filename=\"contract.pdf\"

PDFDATA
--part--

";

fn run(dir: &Path, args: &[&str]) -> Output {
    iqleb()
        .current_dir(dir)
        .args(["convert", "--fail-on-loss", "--output-dir", "out"])
        .args(args)
        .output()
        .unwrap()
}

fn written(dir: &Path) -> usize {
    std::fs::read_dir(dir.join("out")).map_or(0, Iterator::count)
}

#[test]
fn a_document_fan_out_the_flag_does_not_judge_is_refused_up_front() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "at.mbox", MESSAGE.repeat(2));
    write_file(dir.path(), "r.pdf", "%PDF-1.7\n");
    for (args, refusal) in [
        (
            ["at.mbox", "--message", "all", "--to", "html"],
            "--fail-on-loss doesn't apply to document conversions to HTML yet: 'at.mbox' is a",
        ),
        (
            ["at.mbox", "--message", "all", "--to", "plain-text"],
            "--fail-on-loss doesn't apply to document conversions to PLAIN-TEXT yet: 'at.mbox' is a",
        ),
        (
            ["r.pdf", "--table", "all", "--to", "csv"],
            "--fail-on-loss doesn't apply to document conversions to CSV yet: 'r.pdf' is a",
        ),
    ] {
        let real = run(dir.path(), &args);
        assert_eq!(real.status.code(), Some(1), "{args:?}: {}", stderr_of(&real));
        assert!(
            stderr_of(&real).starts_with(refusal),
            "{args:?}: {}",
            stderr_of(&real)
        );
        assert_eq!(written(dir.path()), 0, "{args:?}");
        let planned = run(dir.path(), &[&args[..], &["--dry-run"]].concat());
        assert_eq!(planned.status.code(), Some(1), "{args:?}");
        assert!(
            stdout_of(&planned).contains(refusal),
            "{args:?}: {}",
            stdout_of(&planned)
        );
    }
}

#[test]
fn messages_to_markdown_are_still_judged_one_by_one() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "at.mbox", MESSAGE.repeat(2));
    let output = run(dir.path(), &["at.mbox", "--message", "all", "--to", "md"]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr_of(&output));
    for name in ["at-0001.md", "at-0002.md"] {
        assert!(stderr_of(&output).contains(name), "{}", stderr_of(&output));
    }
    assert_eq!(written(dir.path()), 0);
}
