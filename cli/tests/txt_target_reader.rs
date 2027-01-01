use crate::common::{
    iqleb, run_on, run_on_last, run_on_two, run_with_stdin, stderr_of, stdout_of, write_file,
};

const IDS: &str = "id\n1\n2\n3\n";
const PROSE: &str = "Dear diary\ntoday I wrote a file converter\nit was fun\n";
const NO_TABLE_WARNING: &str = "doesn't look like tabular data";

#[test]
fn a_single_column_txt_converts_to_every_tabular_target_with_the_warning() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "ids.txt", IDS);

    for target in ["parquet", "arrow", "csv", "tsv", "json", "jsonl", "xlsx"] {
        let output = run_on(&["convert", "--to", target], &input);
        assert!(output.status.success(), "{target}: {}", stderr_of(&output));
        assert!(stderr_of(&output).contains(NO_TABLE_WARNING), "{target}");
    }
    assert!(dir.path().join("ids.parquet").exists());
    assert!(dir.path().join("ids.xlsx").exists());
}

#[test]
fn a_single_column_txt_output_matches_the_forced_comma_reader() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "ids.txt", IDS);

    for target in ["csv", "jsonl"] {
        let target_sniffed = run_on(&["convert", "--to", target, "-o", "-"], &input);
        let forced = run_on(
            &["convert", "--to", target, "-o", "-", "--delimiter", ","],
            &input,
        );
        assert!(
            target_sniffed.status.success(),
            "{}",
            stderr_of(&target_sniffed)
        );
        assert!(forced.status.success(), "{}", stderr_of(&forced));
        assert_eq!(target_sniffed.stdout, forced.stdout, "{target}");
        assert!(stderr_of(&target_sniffed).contains(NO_TABLE_WARNING));
        assert!(!stderr_of(&forced).contains(NO_TABLE_WARNING));
    }
    let csv = run_on(&["convert", "--to", "csv", "-o", "-"], &input);
    assert_eq!(stdout_of(&csv), IDS);
}

#[test]
fn a_prose_txt_converts_to_document_targets_as_a_document() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "prose.txt", PROSE);

    for (target, extension) in [("docx", "docx"), ("markdown", "md")] {
        let output = run_on(&["convert", "--to", target], &input);
        assert!(output.status.success(), "{target}: {}", stderr_of(&output));
        assert!(!stderr_of(&output).contains(NO_TABLE_WARNING), "{target}");
        assert!(dir.path().join(format!("prose.{extension}")).exists());
    }
    let text = std::fs::read_to_string(dir.path().join("prose.md")).unwrap();
    assert!(text.contains("today I wrote a file converter"), "{text}");
}

#[test]
fn an_output_path_extension_selects_the_reader() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "ids.txt", IDS);
    let prose = write_file(dir.path(), "prose.txt", PROSE);
    let parquet = dir.path().join("out.parquet");
    let docx = dir.path().join("out.docx");

    let table = run_on_last(&["convert"], &input, &["-o"], &parquet);
    assert!(table.status.success(), "{}", stderr_of(&table));
    assert!(std::fs::read(&parquet).unwrap().starts_with(b"PAR1"));

    let document = run_on_last(&["convert"], &prose, &["-o"], &docx);
    assert!(document.status.success(), "{}", stderr_of(&document));
    assert!(std::fs::read(&docx).unwrap().starts_with(b"PK"));
}

#[test]
fn a_txt_without_a_target_keeps_the_document_default() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "ids.txt", IDS);

    let output = run_on(&["convert"], &input);

    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(dir.path().join("ids.docx").exists());
    assert!(!dir.path().join("ids.parquet").exists());
}

#[test]
fn a_dry_run_without_a_target_plans_the_document_default_for_a_list() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "ids.txt", IDS);

    let output = run_on(&["convert", "--dry-run"], &input);

    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(
        stdout_of(&output).contains("ids.docx"),
        "{}",
        stdout_of(&output)
    );
    assert!(!dir.path().join("ids.docx").exists());
}

#[test]
fn standard_input_read_as_txt_follows_the_target() {
    let table = run_with_stdin(
        &["convert", "-", "--from", "txt", "--to", "csv", "-o", "-"],
        IDS,
    );
    assert!(table.status.success(), "{}", stderr_of(&table));
    assert_eq!(stdout_of(&table), IDS);
    assert!(stderr_of(&table).contains(NO_TABLE_WARNING));

    let dir = tempfile::tempdir().unwrap();
    let parquet = dir.path().join("stdin.parquet");
    let file = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "txt",
            "-o",
            parquet.to_str().unwrap(),
        ],
        IDS,
    );
    assert!(file.status.success(), "{}", stderr_of(&file));
    assert!(std::fs::read(&parquet).unwrap().starts_with(b"PAR1"));
}

#[test]
fn a_batch_of_prose_and_data_txt_files_follows_each_target() {
    let dir = tempfile::tempdir().unwrap();
    let ids = write_file(dir.path(), "ids.txt", IDS);
    let prose = write_file(dir.path(), "prose.txt", PROSE);
    let out = dir.path().join("out");

    let defaults = run_on_two(&["convert"], &ids, &prose);
    assert!(defaults.status.success(), "{}", stderr_of(&defaults));
    assert!(dir.path().join("ids.docx").exists());
    assert!(dir.path().join("prose.docx").exists());

    let tabular = run_on_two(&["convert", "--to", "parquet", "--output-dir"], &out, &ids);
    assert!(tabular.status.success(), "{}", stderr_of(&tabular));
    assert!(out.join("ids.parquet").exists());

    let documents = run_on_two(
        &["convert", "--to", "markdown", "--output-dir"],
        &out,
        &prose,
    );
    assert!(documents.status.success(), "{}", stderr_of(&documents));
    assert!(out.join("prose.md").exists());
}

#[test]
fn an_explicit_delimiter_reads_a_prose_txt_as_a_table() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "prose.txt", PROSE);

    let output = run_on(
        &["convert", "--to", "jsonl", "-o", "-", "--delimiter", "|"],
        &input,
    );

    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(!stderr_of(&output).contains(NO_TABLE_WARNING));
}

#[test]
fn a_multi_file_batch_to_a_tabular_target_reads_every_txt_as_delimited_text() {
    let dir = tempfile::tempdir().unwrap();
    let ids = write_file(dir.path(), "ids.txt", IDS);
    let names = write_file(dir.path(), "names.txt", "name\nada\ngrace\n");

    let output = run_on_two(&["convert", "--to", "parquet"], &ids, &names);

    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(dir.path().join("ids.parquet").exists());
    assert!(dir.path().join("names.parquet").exists());
}

#[test]
fn a_prose_txt_to_a_document_target_creates_a_missing_output_dir() {
    for (target, name) in [("docx", "prose.docx"), ("markdown", "prose.md")] {
        let dir = tempfile::tempdir().unwrap();
        let prose = write_file(dir.path(), "prose.txt", PROSE);
        let other = write_file(dir.path(), "other.txt", PROSE);
        let nested = dir.path().join("a").join("b");

        let dry = run_on_two(
            &["convert", "--dry-run", "--to", target, "--output-dir"],
            &nested,
            &prose,
        );
        assert!(dry.status.success(), "{target}: {}", stderr_of(&dry));
        assert!(!nested.exists(), "{target}");

        let single = run_on_two(
            &["convert", "--to", target, "--output-dir"],
            &nested,
            &prose,
        );
        assert!(single.status.success(), "{target}: {}", stderr_of(&single));
        assert!(nested.join(name).exists(), "{target}");

        let batch_dir = dir.path().join("batch").join("out");
        let batch = iqleb()
            .args(["convert", "--to", target, "--output-dir"])
            .arg(&batch_dir)
            .arg(&prose)
            .arg(&other)
            .output()
            .unwrap();
        assert!(batch.status.success(), "{target}: {}", stderr_of(&batch));
        assert!(batch_dir.join(name).exists(), "{target}");
    }
}

#[test]
fn a_prose_txt_without_a_target_creates_a_missing_output_dir() {
    let dir = tempfile::tempdir().unwrap();
    let prose = write_file(dir.path(), "prose.txt", PROSE);
    let out = dir.path().join("fresh");

    let output = run_on_two(&["convert", "--output-dir"], &out, &prose);

    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(out.join("prose.docx").exists());
}

const NOTE: &str = "Dear Bob,\n\nThanks, see you soon.\nBest, Al\n";
const REFUSAL: &str = "tabular data, and";

#[test]
fn a_comma_every_line_txt_converts_to_document_targets_as_plain_text() {
    let dir = tempfile::tempdir().unwrap();
    let note = write_file(dir.path(), "note.txt", NOTE);
    let one = write_file(dir.path(), "one.txt", "Hello, world.\n");

    for (target, extension) in [("docx", "docx"), ("markdown", "md")] {
        for input in [&note, &one] {
            let output = run_on(&["convert", "--to", target, "--overwrite"], input);
            assert!(output.status.success(), "{target}: {}", stderr_of(&output));
        }
        assert!(dir.path().join(format!("note.{extension}")).exists());
        assert!(dir.path().join(format!("one.{extension}")).exists());
    }
    let text = std::fs::read_to_string(dir.path().join("note.md")).unwrap();
    assert!(text.contains("Thanks, see you soon."), "{text}");

    let named = dir.path().join("named.md");
    let by_name = run_on_last(&["convert"], &note, &["-o"], &named);
    assert!(by_name.status.success(), "{}", stderr_of(&by_name));
    assert!(std::fs::read_to_string(&named)
        .unwrap()
        .contains("Best, Al"));
}

#[test]
fn a_comma_every_line_txt_converts_from_standard_input_to_a_document() {
    let markdown = run_with_stdin(
        &[
            "convert", "-", "--from", "txt", "--to", "markdown", "-o", "-",
        ],
        NOTE,
    );
    assert!(markdown.status.success(), "{}", stderr_of(&markdown));
    assert!(stdout_of(&markdown).contains("Thanks, see you soon."));

    let dir = tempfile::tempdir().unwrap();
    let docx = dir.path().join("stdin.docx");
    let file = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "txt",
            "-o",
            docx.to_str().unwrap(),
        ],
        NOTE,
    );
    assert!(file.status.success(), "{}", stderr_of(&file));
    assert!(std::fs::read(&docx).unwrap().starts_with(b"PK"));
}

#[test]
fn a_batch_and_a_dry_run_treat_a_comma_every_line_txt_as_a_document() {
    let dir = tempfile::tempdir().unwrap();
    let note = write_file(dir.path(), "note.txt", NOTE);
    let one = write_file(dir.path(), "one.txt", "Hello, world.\n");
    let out = dir.path().join("out");

    let dry = iqleb()
        .args(["convert", "--dry-run", "--to", "markdown", "--output-dir"])
        .arg(&out)
        .arg(&note)
        .arg(&one)
        .output()
        .unwrap();
    assert!(dry.status.success(), "{}", stderr_of(&dry));
    assert!(!stderr_of(&dry).contains("refused"), "{}", stderr_of(&dry));
    assert!(!out.exists());

    let batch = iqleb()
        .args(["convert", "--to", "docx", "--output-dir"])
        .arg(&out)
        .arg(&note)
        .arg(&one)
        .output()
        .unwrap();
    assert!(batch.status.success(), "{}", stderr_of(&batch));
    assert!(out.join("note.docx").exists());
    assert!(out.join("one.docx").exists());
}

#[test]
fn a_comma_every_line_txt_keeps_the_sniff_for_tabular_targets_and_inspect() {
    let dir = tempfile::tempdir().unwrap();
    let note = write_file(dir.path(), "note.txt", NOTE);

    let inspected = run_on(&["inspect"], &note);
    assert!(stdout_of(&inspected).contains("delimited text"));

    let sniffed = run_on(&["convert", "--to", "csv", "-o", "-"], &note);
    let forced = run_on(
        &["convert", "--to", "csv", "-o", "-", "--delimiter", ","],
        &note,
    );
    assert!(sniffed.status.success(), "{}", stderr_of(&sniffed));
    assert_eq!(sniffed.stdout, forced.stdout);
}

#[test]
fn an_explicit_tabular_name_or_delimiter_keeps_the_document_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "note.csv", NOTE);
    let txt = write_file(dir.path(), "note.txt", NOTE);

    let by_extension = run_on(&["convert", "--to", "docx", "-o", "-"], &csv);
    assert!(!by_extension.status.success());
    assert!(stderr_of(&by_extension).contains(REFUSAL));

    let from_csv = run_with_stdin(
        &["convert", "-", "--from", "csv", "--to", "docx", "-o", "-"],
        NOTE,
    );
    assert!(!from_csv.status.success());
    assert!(stderr_of(&from_csv).contains(REFUSAL));

    let delimiter = run_on(
        &["convert", "--to", "markdown", "-o", "-", "--delimiter", ","],
        &txt,
    );
    assert!(!delimiter.status.success());
    assert!(stderr_of(&delimiter).contains(REFUSAL));
}
