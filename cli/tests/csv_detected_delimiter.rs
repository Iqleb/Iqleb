use crate::common::{iqleb, run_on, run_on_two, run_with_stdin, stderr_of, stdout_of, write_file};

const SEMICOLON: &str = "name;qty;city\nZoe;3;Berlin\nAmi;5;Paris\n";

fn inspect_json(args: &[&str], input: &std::path::Path) -> serde_json::Value {
    let output = iqleb()
        .args(["inspect", "--json"])
        .args(args)
        .arg(input)
        .output()
        .expect("run inspect");
    assert!(output.status.success(), "{}", stderr_of(&output));
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn a_semicolon_csv_converts_to_the_table_its_declared_delimiter_gives_with_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "export.csv", SEMICOLON);
    let detected = run_on(&["convert", "--to", "jsonl", "-o", "-"], &input);
    let declared = run_on(
        &["convert", "--to", "jsonl", "-o", "-", "--delimiter", ";"],
        &input,
    );
    assert!(detected.status.success(), "{}", stderr_of(&detected));
    assert_eq!(stdout_of(&detected), stdout_of(&declared));
    assert_eq!(
        stdout_of(&detected),
        "{\"name\":\"Zoe\",\"qty\":3,\"city\":\"Berlin\"}\n{\"name\":\"Ami\",\"qty\":5,\"city\":\"Paris\"}\n"
    );
    let stderr = stderr_of(&detected);
    assert!(
        stderr.contains("note: '") && stderr.contains("is read with ';' as its delimiter"),
        "{stderr}"
    );
    assert!(stderr.contains("--delimiter ','"), "{stderr}");
    assert!(
        !stderr_of(&declared).contains("note:"),
        "{}",
        stderr_of(&declared)
    );
}

#[test]
fn a_semicolon_csv_converts_to_xlsx_with_three_columns() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "export.csv", SEMICOLON);
    let xlsx = dir.path().join("export.xlsx");
    let output = run_on_two(&["convert", "-o"], &xlsx, &input);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let value = inspect_json(&[], &xlsx);
    let names: Vec<&str> = value["columns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|column| column["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["name", "qty", "city"]);
    assert_eq!(value["delimiter"], serde_json::Value::Null);
}

#[test]
fn inspect_json_reports_the_delimiter_a_conversion_uses() {
    let dir = tempfile::tempdir().unwrap();
    let semi = write_file(dir.path(), "semi.csv", SEMICOLON);
    let plain = write_file(dir.path(), "plain.csv", "a,b\n1,2\n");
    let tabs = write_file(dir.path(), "tabs.tsv", "a\tb\n1\t2\n");
    let sep = write_file(dir.path(), "sep.csv", "sep=,\na;b\n1;2\n");
    let rows = write_file(dir.path(), "rows.jsonl", "{\"a\":1}\n");
    assert_eq!(inspect_json(&[], &semi)["delimiter"], ";");
    assert_eq!(
        inspect_json(&[], &semi)["columns"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(inspect_json(&["--delimiter", ","], &semi)["delimiter"], ",");
    assert_eq!(inspect_json(&[], &plain)["delimiter"], ",");
    assert_eq!(inspect_json(&[], &tabs)["delimiter"], "\\t");
    assert_eq!(inspect_json(&[], &sep)["delimiter"], ",");
    assert_eq!(
        inspect_json(&[], &rows)["delimiter"],
        serde_json::Value::Null
    );
}

#[test]
fn a_comma_csv_with_semicolons_in_its_cells_stays_comma_without_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "notes.csv", "name,note\nAnna,a;b;c\nBo,c;d;e\n");
    let output = run_on(&["convert", "--to", "jsonl", "-o", "-"], &input);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(
        stdout_of(&output),
        "{\"name\":\"Anna\",\"note\":\"a;b;c\"}\n{\"name\":\"Bo\",\"note\":\"c;d;e\"}\n"
    );
    assert!(
        !stderr_of(&output).contains("note:"),
        "{}",
        stderr_of(&output)
    );
}

#[test]
fn an_explicit_delimiter_or_a_sep_line_turns_detection_off() {
    let dir = tempfile::tempdir().unwrap();
    let semi = write_file(dir.path(), "semi.csv", "a;b\n1;2\n");
    let sep = write_file(dir.path(), "sep.csv", "sep=,\na;b\n1;2\n");
    for (input, extra) in [(&semi, &["--delimiter", ","][..]), (&sep, &[][..])] {
        let output = iqleb()
            .args(["convert", "--to", "jsonl", "-o", "-"])
            .args(extra)
            .arg(input)
            .output()
            .expect("run convert");
        assert!(output.status.success(), "{}", stderr_of(&output));
        assert_eq!(stdout_of(&output), "{\"a;b\":\"1;2\"}\n");
        assert!(
            !stderr_of(&output).contains("note:"),
            "{}",
            stderr_of(&output)
        );
    }
}

#[test]
fn standard_input_named_with_from_keeps_its_formats_delimiter() {
    let output = run_with_stdin(
        &["convert", "-", "--from", "csv", "--to", "jsonl"],
        "a;b\n1;2\n",
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(stdout_of(&output), "{\"a;b\":\"1;2\"}\n");
    assert!(
        stderr_of(&output).contains("pass --delimiter ';'"),
        "{}",
        stderr_of(&output)
    );
}

#[test]
fn the_note_names_the_tsv_and_psv_defaults_it_departs_from() {
    let dir = tempfile::tempdir().unwrap();
    let tsv = write_file(dir.path(), "comma.tsv", "a,b\n1,2\n");
    let psv = write_file(dir.path(), "semi.psv", "a;b\n1;2\n");
    for (input, found, own) in [(&tsv, ",", "\\t"), (&psv, ";", "|")] {
        let output = run_on(&["convert", "--to", "jsonl", "-o", "-"], input);
        assert!(output.status.success(), "{}", stderr_of(&output));
        assert_eq!(stdout_of(&output), "{\"a\":1,\"b\":2}\n");
        let stderr = stderr_of(&output);
        assert!(
            stderr.contains(&format!("is read with '{found}' as its delimiter")),
            "{stderr}"
        );
        assert!(stderr.contains(&format!("--delimiter '{own}'")), "{stderr}");
    }
}
