use crate::common;

use common::{iqleb, stderr_of, write_file};

const SEMICOLON: &str = "a;b;c\n1;2;3\n4;5;6\n";
const PROSE: &str = "just some prose here\nwith lines\nof text\n";

fn notes_of(value: &serde_json::Value, index: usize) -> Vec<String> {
    value["results"][index]
        .get("notes")
        .and_then(|notes| notes.as_array())
        .map(|notes| {
            notes
                .iter()
                .map(|note| note.as_str().unwrap().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn a_wrong_delimiter_warning_is_in_the_json_notes_and_on_stderr() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "semi.csv", SEMICOLON);
    let output = iqleb()
        .args(["convert", "--json", "--to", "jsonl", "--overwrite", "-o"])
        .arg(dir.path().join("semi.jsonl"))
        .arg(&input)
        .output()
        .expect("run iqleb");
    assert!(output.status.success(), "{}", stderr_of(&output));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let notes = notes_of(&value, 0);
    assert_eq!(notes.len(), 1, "{value}");
    assert!(
        notes[0].contains("is read with ';' as its delimiter"),
        "{}",
        notes[0]
    );
    assert_eq!(stderr_of(&output).trim_end(), notes[0]);
}

#[test]
fn prose_txt_converts_to_tabular_in_json_mode_with_the_warning() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "prose.txt", PROSE);
    let output = iqleb()
        .args(["convert", "--json", "--to", "jsonl", "--overwrite", "-o"])
        .arg(dir.path().join("prose.jsonl"))
        .arg(&input)
        .output()
        .expect("run iqleb");
    assert!(output.status.success(), "{}", stderr_of(&output));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        notes_of(&value, 0)[0].contains("doesn't look like tabular data"),
        "{value}"
    );
}

#[test]
fn a_batch_puts_each_files_warning_on_its_own_result() {
    let dir = tempfile::tempdir().unwrap();
    let semi = write_file(dir.path(), "semi.csv", SEMICOLON);
    let clean = write_file(dir.path(), "clean.csv", "a,b\n1,2\n");
    let out = dir.path().join("out");
    let output = iqleb()
        .args(["convert", "--json", "--to", "jsonl", "--output-dir"])
        .arg(&out)
        .arg(&semi)
        .arg(&clean)
        .output()
        .expect("run iqleb");
    assert!(output.status.success(), "{}", stderr_of(&output));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        notes_of(&value, 0)[0].contains("is read with ';' as its delimiter"),
        "{value}"
    );
    assert!(value["results"][1].get("notes").is_none(), "{value}");
}

#[test]
fn an_explicit_delimiter_and_a_clean_file_add_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let semi = write_file(dir.path(), "semi.csv", SEMICOLON);
    let clean = write_file(dir.path(), "clean.csv", "a,b\n1,2\n");
    for (input, extra) in [(&semi, vec!["--delimiter", ";"]), (&clean, vec![])] {
        let output = iqleb()
            .args(["convert", "--json", "--to", "jsonl", "--overwrite", "-o"])
            .arg(dir.path().join("out.jsonl"))
            .args(&extra)
            .arg(input)
            .output()
            .expect("run iqleb");
        assert!(output.status.success(), "{}", stderr_of(&output));
        let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(value["results"][0].get("notes").is_none(), "{value}");
        assert_eq!(stderr_of(&output), "");
    }
}

#[test]
fn compressed_text_copied_into_an_archive_gets_no_delimiter_note() {
    let dir = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        let output = iqleb()
            .current_dir(dir.path())
            .arg("convert")
            .args(args)
            .output()
            .expect("run iqleb");
        let text = stderr_of(&output);
        assert!(output.status.success(), "{args:?}: {text}");
        text
    };
    for (name, rows) in [
        ("semi.csv.gz", r#"[{"a;b;c": "1;2;3"}, {"a;b;c": "4;5;6"}]"#),
        ("prose.txt.gz", r#"[{"some prose": "with lines"}]"#),
    ] {
        write_file(dir.path(), "rows.json", rows);
        run(&["rows.json", "-o", "rows.csv.gz", "--overwrite"]);
        std::fs::rename(dir.path().join("rows.csv.gz"), dir.path().join(name)).unwrap();
        assert!(run(&[name, "--to", "jsonl", "--overwrite"]).contains("--delimiter"));
        for to in ["zip", "tar"] {
            assert!(!run(&[name, "--to", to, "--overwrite"]).contains("delimiter"));
        }
    }
}
