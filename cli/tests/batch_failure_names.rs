use crate::common;

use common::{convert_in, stderr_of, write_file};
use std::path::Path;

fn failure_lines(dir: &Path, args: &[&str]) -> Vec<String> {
    let output = convert_in(dir, args);
    assert_eq!(output.status.code(), Some(1), "{args:?}");
    let stderr = stderr_of(&output);
    let mut lines: Vec<String> = stderr.lines().map(str::to_owned).collect();
    assert!(lines
        .pop()
        .is_some_and(|last| last.ends_with("conversions failed.")));
    lines
}

#[test]
fn every_failure_line_of_a_batch_names_its_input_once() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["deck.pptx", "talk.pptx", "y.zip", "z.zip"] {
        write_file(dir.path(), name, "x");
    }
    write_file(dir.path(), "a.csv", "a\n1\n");
    write_file(dir.path(), "j.json", "[{\"a\":1}]");
    write_file(
        dir.path(),
        "in.mbox",
        "From a@b Mon Jan  1 00:00:00 2024\nFrom: a@b\nSubject: ok\n\nfine\n",
    );
    for (args, expected) in [
        (
            &["deck.pptx", "talk.pptx"][..],
            &[
                "deck.pptx: PowerPoint presentation has no default",
                "talk.pptx: PowerPoint presentation has no default",
            ][..],
        ),
        (
            &[
                "a.csv",
                "j.json",
                "--to",
                "parquet",
                "--output-compression",
                "gzip",
            ],
            &[
                "a.csv: --output-compression gzip only applies",
                "j.json: --output-compression gzip only applies",
            ],
        ),
        (
            &[
                "in.mbox",
                "--message",
                "all",
                "--to",
                "plain-text",
                "--output-compression",
                "gzip",
            ],
            &["in.mbox: --output-compression gzip only applies"],
        ),
        (
            &["y.zip", "z.zip", "--to", "zip"],
            &["'y.zip' is already ZIP", "'z.zip' is already ZIP"],
        ),
        (
            &["a.csv", "j.json", "--to", "parquet", "--svg-size", "2x"],
            &[
                "a.csv: --svg-size only applies",
                "j.json: --svg-size only applies",
            ],
        ),
    ] {
        let lines = failure_lines(dir.path(), args);
        assert_eq!(lines.len(), expected.len(), "{lines:?}");
        for (line, expected) in lines.iter().zip(expected) {
            assert!(line.starts_with(expected), "{line}");
            let name = expected.split(['\'', ':']).find(|part| !part.is_empty());
            assert_eq!(line.matches(name.unwrap()).count(), 1, "{line}");
        }
    }
}
