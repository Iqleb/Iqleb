use crate::common;

use common::{iqleb, run_with_stdin, stderr_of, stdout_of, write_file};

#[test]
fn inspect_and_convert_honor_custom_input_markers() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "export.csv",
        "# generated\n'id','note'\n'001','first line\nsecond line with \\'quote\\''\n'002','plain'\n",
    );

    let inspection = iqleb()
        .args([
            "inspect",
            "--json",
            "--quote",
            "'",
            "--escape",
            "\\",
            "--comment",
            "#",
            "--all-strings",
        ])
        .arg(&input)
        .output()
        .expect("run inspection");
    assert!(inspection.status.success(), "{}", stderr_of(&inspection));
    let inspected = stdout_of(&inspection);
    assert!(inspected.contains("\"id\""), "{inspected}");
    assert!(
        inspected.contains("first line\\nsecond line with 'quote'"),
        "{inspected}"
    );

    let output = dir.path().join("export.jsonl");
    let conversion = iqleb()
        .args([
            "convert",
            "--to",
            "jsonl",
            "--output",
            output.to_str().unwrap(),
            "--quote",
            "'",
            "--escape",
            "\\",
            "--comment",
            "#",
            "--all-strings",
        ])
        .arg(&input)
        .output()
        .expect("run conversion");
    assert!(conversion.status.success(), "{}", stderr_of(&conversion));
    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        "{\"id\":\"001\",\"note\":\"first line\\nsecond line with 'quote'\"}\n{\"id\":\"002\",\"note\":\"plain\"}\n"
    );
}

#[test]
fn invalid_custom_marker_names_its_flag() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", "id,name\n1,Amina\n");
    let output = iqleb()
        .args(["inspect", "--quote", "two"])
        .arg(&input)
        .output()
        .expect("run inspection with invalid quote");

    assert!(!output.status.success());
    assert!(stderr_of(&output).contains("--quote must be a single ASCII character"));
}

#[test]
fn a_non_ascii_delimiter_is_refused_as_not_a_single_ascii_character() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "data.csv",
        "id¬name
1¬Amina
",
    );
    let output = iqleb()
        .args(["convert", "--to", "jsonl", "-o", "-", "--delimiter", "¬"])
        .arg(&input)
        .output()
        .expect("run conversion with a non-ASCII delimiter");

    assert!(!output.status.success());
    let stderr = stderr_of(&output);
    assert!(
        stderr.contains("--delimiter must be a single ASCII character"),
        "{stderr}"
    );
}

#[test]
fn a_marker_conflict_keeps_its_message_and_reports_marker_tokens() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", "id,name\n1,Amina\n");

    let human = iqleb()
        .args(["convert", "--to", "jsonl", "--quote", ","])
        .arg(&input)
        .output()
        .expect("run conversion with a conflicting quote");
    assert!(!human.status.success());
    assert_eq!(
        stderr_of(&human).trim(),
        "The delimiter and quote characters (--delimiter and --quote on the command line) must differ (both ',')."
    );

    let json = iqleb()
        .args(["convert", "--json", "--to", "jsonl", "--quote", ","])
        .arg(&input)
        .output()
        .expect("run JSON conversion with a conflicting quote");
    let value: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    let result = &value["results"][0];
    assert_eq!(result["errorKind"], "invalid-csv-dialect", "{value}");
    assert_eq!(
        result["errorFields"],
        serde_json::json!({
            "reason": "same-marker",
            "marker": "delimiter",
            "otherMarker": "quote",
        }),
        "{value}"
    );
}

#[test]
fn a_semicolon_csv_names_the_delimiter_flag_on_convert_and_inspect() {
    let dir = tempfile::tempdir().unwrap();
    let semi = write_file(
        dir.path(),
        "semi.csv",
        "name;qty;city\nZoe;3;Berlin\nAmi;5;Paris\n",
    );
    let plain = write_file(dir.path(), "plain.csv", "name,qty\nZoe,3\n");

    for args in [&["inspect"][..], &["convert", "--to", "jsonl"][..]] {
        let output = iqleb().args(args).arg(&semi).output().expect("run iqleb");
        let stderr = stderr_of(&output);
        assert!(output.status.success(), "{stderr}");
        assert!(
            stderr.contains("is read with ';' as its delimiter"),
            "{stderr}"
        );
        assert!(stderr.contains("--delimiter ','"), "{stderr}");
    }

    let batch = iqleb()
        .args(["convert", "--to", "json"])
        .arg(&semi)
        .arg(&plain)
        .output()
        .expect("run batch conversion");
    let stderr = stderr_of(&batch);
    assert!(batch.status.success(), "{stderr}");
    assert_eq!(stderr.matches("--delimiter").count(), 1, "{stderr}");
}

#[test]
fn a_decimal_comma_csv_is_read_with_its_semicolon() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "semidec.csv",
        "name;price\nTea;1,5\nCake;2,25\n",
    );

    for args in [&["inspect"][..], &["convert", "--to", "jsonl"][..]] {
        let output = iqleb().args(args).arg(&input).output().expect("run iqleb");
        let stderr = stderr_of(&output);
        assert!(output.status.success(), "{stderr}");
        assert!(
            stderr.contains("is read with ';' as its delimiter"),
            "{stderr}"
        );
    }
    let output = iqleb()
        .args(["convert", "--to", "jsonl", "-o", "-"])
        .arg(&input)
        .output()
        .expect("run iqleb");
    assert_eq!(
        stdout_of(&output),
        "{\"name\":\"Tea\",\"price\":\"1,5\"}\n{\"name\":\"Cake\",\"price\":\"2,25\"}\n"
    );
}

#[test]
fn a_piped_semicolon_csv_names_the_delimiter_flag() {
    let dir = tempfile::tempdir().unwrap();
    let content = "name;qty\nZoe;3\n";
    let semi = write_file(dir.path(), "semi.csv", content);

    let from_file = iqleb()
        .args(["convert", "--to", "jsonl", "-o", "-"])
        .arg(&semi)
        .output()
        .expect("run iqleb");
    let from_stdin = run_with_stdin(&["convert", "-", "--from", "csv", "--to", "jsonl"], content);
    let stderr = stderr_of(&from_file);
    assert!(from_file.status.success(), "{stderr}");
    assert!(
        stderr.contains("is read with ';' as its delimiter"),
        "{stderr}"
    );
    assert_eq!(stdout_of(&from_file), "{\"name\":\"Zoe\",\"qty\":3}\n");
    let stderr = stderr_of(&from_stdin);
    assert!(from_stdin.status.success(), "{stderr}");
    assert!(stderr.contains("--delimiter ';'"), "{stderr}");
    assert_eq!(stdout_of(&from_stdin), "{\"name;qty\":\"Zoe;3\"}\n");
}

#[test]
fn no_delimiter_warning_without_a_competing_delimiter_or_with_an_explicit_one() {
    let dir = tempfile::tempdir().unwrap();
    let single = write_file(dir.path(), "single.csv", "value\n1\n2\n");
    let semi = write_file(dir.path(), "semi.csv", "name;qty\nZoe;3\n");

    for args in [&["inspect"][..], &["convert", "--to", "jsonl"][..]] {
        for (input, extra) in [(&single, &[][..]), (&semi, &["--delimiter", ";"][..])] {
            let output = iqleb()
                .args(args)
                .args(extra)
                .arg(input)
                .output()
                .expect("run iqleb");
            let stderr = stderr_of(&output);
            assert!(output.status.success(), "{stderr}");
            assert!(!stderr.contains("--delimiter"), "{stderr}");
        }
    }
}

#[test]
fn piped_prose_txt_warns_once_on_every_route() {
    let dir = tempfile::tempdir().unwrap();
    let content = "Dear team\nThe quarterly meeting moved to Monday\nPlease bring the reports\n";
    let memo = write_file(dir.path(), "memo.txt", content);
    let expected_md =
        "Dear team\\\nThe quarterly meeting moved to Monday\\\nPlease bring the reports\n";

    let to_stdout = iqleb()
        .args(["convert", "--to", "markdown", "-o", "-"])
        .arg(&memo)
        .output()
        .expect("run iqleb");
    assert!(to_stdout.status.success(), "{}", stderr_of(&to_stdout));
    assert_eq!(stdout_of(&to_stdout), expected_md);
    assert!(!stderr_of(&to_stdout).contains("doesn't look like tabular data"));

    let tabular = iqleb()
        .args(["convert", "--to", "jsonl", "-o", "-"])
        .arg(&memo)
        .output()
        .expect("run iqleb");
    assert!(tabular.status.success(), "{}", stderr_of(&tabular));
    assert_eq!(
        stderr_of(&tabular)
            .matches("doesn't look like tabular data")
            .count(),
        1
    );
}

const NOTES: &str = "shopping list\nmilk\neggs, large\nbread\n";

#[test]
fn a_txt_with_no_recurring_delimiter_and_a_stray_comma_names_the_comma_split_for_a_table_target() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "notes.txt", NOTES);
    let convert = iqleb()
        .args(["convert", "--to", "jsonl", "-o", "-"])
        .arg(&input)
        .output()
        .expect("run convert");
    assert!(!convert.status.success());
    let convert_err = stderr_of(&convert);
    assert!(
        convert_err.contains("line 3 has 2 fields where 1 expected"),
        "{convert_err}"
    );

    let inspect = iqleb()
        .arg("inspect")
        .arg(&input)
        .output()
        .expect("run inspect");
    assert!(inspect.status.success(), "{}", stderr_of(&inspect));
    let inspected = stdout_of(&inspect);
    assert!(inspected.contains("plain text document"), "{inspected}");
}

#[test]
fn a_txt_with_no_recurring_delimiter_reads_as_one_column_with_an_explicit_delimiter() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "notes.txt", NOTES);
    let output = iqleb()
        .args(["convert", "--to", "jsonl", "-o", "-", "--delimiter", "|"])
        .arg(&input)
        .output()
        .expect("run convert");
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(
        stdout_of(&output),
        "{\"shopping list\":\"milk\"}\n{\"shopping list\":\"eggs, large\"}\n{\"shopping list\":\"bread\"}\n"
    );
}

fn convert_escaped(dir: &std::path::Path, input: &std::path::Path, extra: &[&str]) -> String {
    let output = dir.join("escaped.jsonl");
    let conversion = iqleb()
        .args([
            "convert",
            "--overwrite",
            "--to",
            "jsonl",
            "--all-strings",
            "--escape",
            "\\",
            "-o",
        ])
        .arg(&output)
        .args(extra)
        .arg(input)
        .output()
        .expect("run conversion");
    assert!(conversion.status.success(), "{}", stderr_of(&conversion));
    std::fs::read_to_string(output).unwrap()
}

#[test]
fn inside_quotes_the_escape_is_removed_before_any_character() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "escapes.csv",
        "kind,value\npath,\"C:\\temp\\new\"\nline,\"a\\nb\"\nslash,\"a\\\\b\"\nquote,\"say \\\"hi\\\"\"\ncomma,\"a\\,b\"\n",
    );
    assert_eq!(
        convert_escaped(dir.path(), &input, &[]),
        concat!(
            "{\"kind\":\"path\",\"value\":\"C:tempnew\"}\n",
            "{\"kind\":\"line\",\"value\":\"anb\"}\n",
            "{\"kind\":\"slash\",\"value\":\"a\\\\b\"}\n",
            "{\"kind\":\"quote\",\"value\":\"say \\\"hi\\\"\"}\n",
            "{\"kind\":\"comma\",\"value\":\"a,b\"}\n",
        )
    );
}

#[test]
fn the_escape_combines_with_a_custom_quote() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "single.csv",
        "kind,value\npath,'C:\\temp\\new'\nquote,'it\\'s'\ndouble,\"x\\y\"\n",
    );
    assert_eq!(
        convert_escaped(dir.path(), &input, &["--quote", "'"]),
        concat!(
            "{\"kind\":\"path\",\"value\":\"C:tempnew\"}\n",
            "{\"kind\":\"quote\",\"value\":\"it's\"}\n",
            "{\"kind\":\"double\",\"value\":\"\\\"x\\\\y\\\"\"}\n",
        )
    );
}

#[test]
fn outside_quotes_the_escape_is_an_ordinary_byte() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "plain.csv",
        "kind,value\nquote,x\\\"y\nslash,x\\\\y\n",
    );
    assert_eq!(
        convert_escaped(dir.path(), &input, &[]),
        concat!(
            "{\"kind\":\"quote\",\"value\":\"x\\\\\\\"y\"}\n",
            "{\"kind\":\"slash\",\"value\":\"x\\\\\\\\y\"}\n",
        )
    );
}

#[test]
fn an_unquoted_escaped_delimiter_is_still_split_and_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "split.csv", "a,b\nx\\,y,z\n");
    for command in ["convert", "inspect"] {
        let mut args = vec![command];
        if command == "convert" {
            args.extend(["--to", "jsonl", "-o", "-"]);
        }
        let output = iqleb()
            .args(args)
            .args(["--escape", "\\"])
            .arg(&input)
            .output()
            .expect("run command");
        assert!(!output.status.success());
        assert!(
            stderr_of(&output).contains("line 2 has 3 fields where 2 expected"),
            "{}",
            stderr_of(&output)
        );
    }
}

#[test]
fn the_escape_reads_the_same_on_a_file_past_the_chunk_size_serially_and_in_parallel() {
    let dir = tempfile::tempdir().unwrap();
    let boundary = 8 * 1024 * 1024;
    let head = "id,note\n";
    let row = "1,\"filler\"\n";
    let target = "2,\"x\\\"y\"\n";
    let rows = (boundary - head.len() - 64) / row.len();
    let filler = boundary - 1 - head.len() - rows * row.len() - 9;
    let mut text = String::from(head);
    text.push_str(&row.repeat(rows));
    text.push_str("3,\"");
    text.push_str(&"p".repeat(filler));
    text.push_str("\"\n");
    text.push_str(target);
    text.push_str(&row.repeat(rows / 4));
    assert_eq!(text.find("x\\\"").unwrap() + 1, boundary - 1);
    let input = write_file(dir.path(), "large.csv", &text);
    let serial = convert_escaped(dir.path(), &input, &["--jobs", "1"]);
    let parallel = convert_escaped(dir.path(), &input, &[]);
    assert_eq!(serial, parallel);
    assert!(serial.contains("{\"id\":\"2\",\"note\":\"x\\\"y\"}\n"));
    assert_eq!(serial.lines().count(), rows + 2 + rows / 4);
}

#[test]
fn inspect_shows_the_escape_removed_inside_quotes() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "inspect.csv",
        "kind,value\npath,\"C:\\temp\\new\"\n",
    );
    let inspection = iqleb()
        .args(["inspect", "--json", "--escape", "\\", "--all-strings"])
        .arg(&input)
        .output()
        .expect("run inspection");
    assert!(inspection.status.success(), "{}", stderr_of(&inspection));
    assert!(stdout_of(&inspection).contains("C:tempnew"));
}

#[test]
fn an_escaped_space_leading_a_quoted_cell_keeps_the_column_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "padded.csv", "n,b\n\"\\  5\",\" x\"\n7,y\n");
    let output = iqleb()
        .args(["convert", "--to", "jsonl", "--escape", "\\", "-o", "-"])
        .arg(&input)
        .output()
        .expect("run conversion");
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(stdout_of(&output).contains("{\"n\":\"  5\",\"b\":\" x\"}"));
}

#[test]
fn a_comment_line_ending_in_the_escape_still_ends_at_the_line_break() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "comment.csv", "# note\\\na,b\n1,2\n");
    assert_eq!(
        convert_escaped(dir.path(), &input, &["--comment", "#"]),
        "{\"a\":\"1\",\"b\":\"2\"}\n"
    );
}

#[test]
fn an_escape_equal_to_the_quote_is_refused_for_convert_and_inspect() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "same.csv", "a,b\n'x''y',z\n");
    for (quote, escape) in [("\"", "\""), ("'", "'")] {
        for command in ["convert", "inspect"] {
            let mut args = vec![command];
            if command == "convert" {
                args.extend(["--to", "jsonl", "-o", "-"]);
            }
            let output = iqleb()
                .args(args)
                .args(["--quote", quote, "--escape", escape])
                .arg(&input)
                .output()
                .expect("run command");
            assert!(!output.status.success());
            assert!(
                stderr_of(&output).contains("The quote and escape characters (--quote and --escape on the command line) must differ"),
                "{}",
                stderr_of(&output)
            );
        }
    }
}
