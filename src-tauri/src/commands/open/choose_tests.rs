use super::*;

fn recorded() -> (
    tempfile::TempDir,
    KnownOutputs,
    KnownInputs,
    PathBuf,
    PathBuf,
) {
    let dir = tempfile::tempdir().unwrap();
    let result = dir.path().join("orders.parquet");
    let source = dir.path().join("orders.csv");
    std::fs::write(&result, b"data").unwrap();
    std::fs::write(&source, b"a,b\n").unwrap();
    let outputs = KnownOutputs::default();
    outputs.record(result.clone());
    let inputs = KnownInputs::default();
    inputs.record(&source);
    (dir, outputs, inputs, result, source)
}

fn text(path: &Path) -> String {
    path.display().to_string()
}

#[test]
fn a_path_in_neither_registry_is_forbidden_whether_or_not_the_system_has_a_chooser() {
    let (dir, outputs, inputs, _, _) = recorded();
    let other = dir.path().join("other.csv");
    std::fs::write(&other, b"a,b\n").unwrap();

    for offered in [true, false] {
        for path in [other.as_path(), dir.path()] {
            let error = choosable(offered, &outputs, &inputs, &text(path)).unwrap_err();

            assert_eq!(error.kind, "forbidden");
            assert!(error.fields.is_empty());
        }
    }
}

#[test]
fn a_known_path_is_forbidden_where_the_system_has_no_chooser() {
    let (_dir, outputs, inputs, result, source) = recorded();

    for path in [&result, &source] {
        let error = choosable(false, &outputs, &inputs, &text(path)).unwrap_err();

        assert_eq!(error.kind, "forbidden");
        assert!(error.fields.is_empty());
    }
}

#[test]
fn only_windows_has_a_chooser() {
    assert_eq!(CHOOSER_OFFERED, cfg!(windows));
}

#[test]
fn a_recorded_result_and_a_recorded_source_both_pass() {
    let (_dir, outputs, inputs, result, source) = recorded();

    assert_eq!(
        choosable(true, &outputs, &inputs, &text(&result)).unwrap(),
        result
    );
    assert_eq!(
        choosable(true, &outputs, &inputs, &text(&source)).unwrap(),
        source
    );
}

#[test]
fn a_deleted_result_reports_output_missing() {
    let (_dir, outputs, inputs, result, _) = recorded();
    std::fs::remove_file(&result).unwrap();

    let error = choosable(true, &outputs, &inputs, &text(&result)).unwrap_err();

    assert_eq!(error.kind, "output-missing");
    assert_eq!(error.fields["file"], "orders.parquet");
}

#[test]
fn a_deleted_source_reports_source_missing() {
    let (_dir, outputs, inputs, _, source) = recorded();
    std::fs::remove_file(&source).unwrap();

    let error = choosable(true, &outputs, &inputs, &text(&source)).unwrap_err();

    assert_eq!(error.kind, "source-missing");
    assert_eq!(error.fields["file"], "orders.csv");
}
