use super::*;
#[cfg(any(windows, target_os = "linux"))]
use crate::test_support::non_unicode_name;
#[cfg(any(windows, target_os = "linux"))]
use std::path::PathBuf;

#[test]
fn a_destination_created_after_reservation_is_preserved() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("data.csv");
    std::fs::write(&input, "n\n17\n").unwrap();
    let planned = Saving::default()
        .files(vec![input.clone()], OutputFormat::Jsonl)
        .unwrap();
    let output = planned[0].1.as_ref().unwrap().path().to_path_buf();
    std::fs::write(&output, b"OTHER WRITER").unwrap();
    let outcome = convert_one(&input, &planned[0].1, OutputFormat::Jsonl);
    assert!(outcome.result.is_err());
    drop(planned);
    assert_eq!(std::fs::read(&output).unwrap(), b"OTHER WRITER");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
}

const WRAPPED_JSON: &str = r#"{"rows": [{"a": 1}, {"a": 2}]}"#;
const WRAPPER_NOTE: &str =
    "Read the array under key 'rows' — the largest array of objects in the top-level JSON object.";

fn convert_all<N: AsRef<Path>>(
    dir: &Path,
    files: &[(N, &str)],
    to: OutputFormat,
) -> (BatchSummary, String, String) {
    let inputs = files
        .iter()
        .map(|(name, contents)| {
            let input = dir.join(name);
            std::fs::write(&input, contents).unwrap();
            input
        })
        .collect();
    let planned = Saving::default().files(inputs, to).unwrap();
    let outcomes: Vec<FileOutcome> = planned
        .iter()
        .map(|(input, output)| convert_one(input, output, to))
        .collect();
    let summary = summarize(&outcomes);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    console_report(&outcomes, &summary, &mut out, &mut err);
    (
        summary,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn a_context_menu_conversion_shows_its_note_in_the_toast_and_the_console() {
    let dir = tempfile::tempdir().unwrap();
    let (summary, out, err) = convert_all(
        dir.path(),
        &[("wrapped.json", WRAPPED_JSON)],
        OutputFormat::Csv,
    );
    let body = format!("Converted to wrapped.csv. {WRAPPER_NOTE}");
    assert_eq!(summary.body, body);
    assert!(summary.all_ok);
    assert!(out.ends_with(&format!("Iqleb: {body}\n")), "{out}");
    assert_eq!(err, format!("note: {WRAPPER_NOTE}\n"));
}

#[test]
fn markdown_to_plain_text_counts_its_warnings_in_the_toast_and_lists_them_in_the_console() {
    let dir = tempfile::tempdir().unwrap();
    let markdown = "# Title\n\nHello *world*.\n\n> quoted\n";
    let (summary, _, err) = convert_all(
        dir.path(),
        &[("note.md", markdown)],
        OutputFormat::PlainText,
    );
    assert_eq!(summary.body, "Converted to note.txt with 2 notes");
    assert!(summary.all_ok);
    assert_eq!(
        err,
        "warning: [unsupported-content] block quote: Block-quote structure is not \
         represented; nested paragraph text is retained in flow order.\n\
         warning: [fidelity-loss] document formatting: Plain-text output retains logical \
         text but flattens headings, paragraph layout, code styling, tables, links, and \
         direction metadata.\n"
    );
}

#[test]
fn a_batch_with_noted_and_unnoted_files_counts_the_noted_ones_in_one_toast() {
    let dir = tempfile::tempdir().unwrap();
    let files = [
        ("wrapped.json", WRAPPED_JSON),
        ("plain.json", r#"[{"a": 1}]"#),
    ];
    let (summary, _, err) = convert_all(dir.path(), &files, OutputFormat::Csv);
    assert_eq!(summary.title, "Iqleb");
    assert_eq!(summary.body, "Converted 2 files, 1 with notes");
    assert!(summary.all_ok);
    assert_eq!(
        err,
        format!(
            "note: {}: {WRAPPER_NOTE}\n",
            dir.path().join("wrapped.json").display()
        )
    );
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn an_output_name_too_long_to_write_fails_only_its_own_file() {
    let dir = tempfile::tempdir().unwrap();
    let prefix = "n".repeat(249);
    let too_long = PathBuf::from(non_unicode_name(&prefix, ".json"));
    assert!(too_long.to_str().is_none(), "fixture must be non-Unicode");
    let (summary, out, err) = convert_all(
        dir.path(),
        &[
            (PathBuf::from("plain.json"), r#"[{"a": 1}]"#),
            (too_long.clone(), r#"[{"a": 2}]"#),
        ],
        OutputFormat::Parquet,
    );
    assert!(!summary.all_ok);
    assert_eq!(summary.title, "Iqleb — 1 of 2 converted");
    assert_eq!(
        summary.body,
        format!("Failed: {}…{}\u{FFFD}.json", "n".repeat(23), "n".repeat(18))
    );
    assert!(
        out.starts_with(&format!(
            "ok: {} -> {}\n",
            dir.path().join("plain.json").display(),
            dir.path().join("plain.parquet").display()
        )),
        "{out}"
    );
    assert!(
        err.starts_with(&format!(
            "failed: {}: Failed while writing '{}': ",
            dir.path().join(&too_long).display(),
            dir.path()
                .join(non_unicode_name(&prefix, ".parquet"))
                .display()
        )),
        "{err}"
    );
    assert!(err.contains("The file name is too long"), "{err}");
    assert!(dir.path().join("plain.parquet").is_file());
}

fn semicolon_advice(name: &str) -> String {
    format!(
        "{name} was read with ';' as its delimiter, because ';' recurs in its first lines \
         where ',', the default for its extension, does not. To split it on ',' instead, \
         open it in Iqleb and set ',' under Separator in Inspect."
    )
}

#[test]
fn a_semicolon_csv_names_its_delimiter_in_the_toast_and_the_console() {
    let dir = tempfile::tempdir().unwrap();
    let (summary, _, err) = convert_all(
        dir.path(),
        &[("semi.csv", "name;qty\nwidget;5\ngadget;7\n")],
        OutputFormat::Parquet,
    );
    let advice = semicolon_advice("semi.csv");
    assert!(summary.all_ok);
    assert_eq!(summary.body, format!("Converted to semi.parquet. {advice}"));
    assert_eq!(err, format!("note: {advice}\n"));
}

#[test]
fn a_failed_semicolon_csv_keeps_its_cause_in_the_toast_and_the_delimiter_advice_in_the_console() {
    let dir = tempfile::tempdir().unwrap();
    let (summary, _, err) = convert_all(
        dir.path(),
        &[("prices.csv", "name;price\nwidget;1,5\ngadget;2;3\n")],
        OutputFormat::Parquet,
    );
    let advice = semicolon_advice("prices.csv");
    assert!(!summary.all_ok);
    assert_eq!(summary.title, "Iqleb — conversion failed");
    assert!(
        summary
            .body
            .starts_with("Failed while reading prices.csv: "),
        "{}",
        summary.body
    );
    assert!(!summary.body.contains(&advice), "{}", summary.body);
    assert!(err.contains(&format!("\n{advice}\n")), "{err}");
}
