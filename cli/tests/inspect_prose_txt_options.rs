use crate::common::{run_between, stderr_of, stdout_of, write_file};

const SENTENCE: &str = "only applies to delimited text (CSV, TSV, PSV and TXT tables) inputs, not to a TXT read as a plain text document.";

fn inspect(path: &std::path::Path, option: &[&str]) -> std::process::Output {
    run_between(&["inspect"], path, option)
}

#[test]
fn a_prose_txt_is_refused_the_delimited_text_options() {
    let dir = tempfile::tempdir().unwrap();
    let prose = write_file(
        dir.path(),
        "prose.txt",
        "Hello there, this is a plain sentence.\nAnd this is another one; it has words.\n",
    );
    for option in [
        vec!["--quote", "'"],
        vec!["--escape", "\\"],
        vec!["--comment", "#"],
        vec!["--no-header"],
    ] {
        let output = inspect(&prose, &option);
        assert_eq!(output.status.code(), Some(1), "{option:?}");
        let expected = format!(
            "'{}' is plain text document — {} {SENTENCE}",
            prose.display(),
            option[0]
        );
        assert!(
            stderr_of(&output).contains(&expected),
            "{option:?}: {}",
            stderr_of(&output)
        );
        assert!(stdout_of(&output).is_empty(), "{option:?}");
    }
}

#[test]
fn a_delimited_txt_still_accepts_the_delimited_text_options() {
    let dir = tempfile::tempdir().unwrap();
    let table = write_file(dir.path(), "table.txt", "id;name\n1;a\n2;b\n");
    for option in [vec!["--quote", "'"], vec!["--no-header"]] {
        let output = inspect(&table, &option);
        assert!(
            output.status.success(),
            "{option:?}: {}",
            stderr_of(&output)
        );
        assert!(!stderr_of(&output).contains("only applies"), "{option:?}");
    }
}
