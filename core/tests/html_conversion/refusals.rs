use super::support::{run, stage};
use iqleb_core::{IqlebError, OutputFormat};

fn refusal(error: IqlebError) -> (String, &'static str) {
    match error {
        IqlebError::DocumentRefused { code, message, .. } => (message, code),
        other => panic!("not a document refusal: {other:?}"),
    }
}

#[test]
fn pathological_nesting_refuses_before_any_output_exists() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = stage(
        directory.path(),
        "deep.html",
        format!("{}x", "<div>".repeat(1000)),
    );
    let output = directory.path().join("deep.docx");
    let (message, code) = refusal(run(&input, &output, OutputFormat::Docx).expect_err("refused"));
    assert_eq!(code, "limit-exceeded");
    assert!(message.contains("nesting depth"), "{message}");
    assert!(!output.exists());
}

#[test]
fn an_unsupported_declared_encoding_is_refused_by_name() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = stage(
        directory.path(),
        "sjis.html",
        "<meta charset=shift_jis><p>x</p>",
    );
    let output = directory.path().join("sjis.md");
    let (message, code) =
        refusal(run(&input, &output, OutputFormat::Markdown).expect_err("refused"));
    assert_eq!(code, "unsupported-encoding");
    assert!(message.contains("shift_jis"), "{message}");
    assert!(!output.exists());
}

#[test]
fn tabular_and_html_targets_are_not_offered() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = stage(directory.path(), "t.html", "<table><tr><td>a</table>");
    for (to, name) in [
        (OutputFormat::Csv, "t.csv"),
        (OutputFormat::Parquet, "t.parquet"),
    ] {
        let error = run(&input, &directory.path().join(name), to).expect_err("not offered");
        assert!(
            matches!(error, IqlebError::UnsupportedConversion { .. }),
            "{error:?}"
        );
    }
}

#[test]
fn an_empty_file_is_refused_like_other_empty_documents() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = stage(directory.path(), "empty.html", "");
    let error = run(
        &input,
        &directory.path().join("empty.docx"),
        OutputFormat::Docx,
    )
    .expect_err("refused");
    assert!(matches!(error, IqlebError::EmptyInput { .. }), "{error:?}");
}

#[test]
fn an_existing_destination_is_untouched_when_the_read_is_refused() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = stage(
        directory.path(),
        "deep.html",
        format!("{}x", "<div>".repeat(1000)),
    );
    let output = directory.path().join("keep.txt");
    std::fs::write(&output, "keep me").expect("existing output");
    run(&input, &output, OutputFormat::PlainText).expect_err("refused");
    assert_eq!(std::fs::read_to_string(&output).expect("output"), "keep me");
}
