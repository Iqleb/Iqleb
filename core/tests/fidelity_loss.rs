use crate::common::write_file;
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat};

fn strict() -> ConvertOptions {
    ConvertOptions {
        to: OutputFormat::Xlsx,
        fail_on_loss: true,
        ..Default::default()
    }
}

fn staging_files(dir: &std::path::Path) -> usize {
    std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".iqleb-tmp"))
        .count()
}

#[test]
fn a_lossy_conversion_is_refused_before_publishing() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "ids.csv", "id\n0.1234567890123456789\n");
    let output = write_file(dir.path(), "ids.xlsx", "kept");

    let error = convert(&input, &output, &strict(), |_| {}).unwrap_err();

    assert!(matches!(error, IqlebError::FidelityLoss { .. }), "{error}");
    assert_eq!(error.kind(), "fidelity-loss");
    assert_eq!(std::fs::read(&output).unwrap(), b"kept");
    assert_eq!(staging_files(dir.path()), 0);
}

#[test]
fn the_same_conversion_publishes_with_a_note_by_default() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "ids.csv", "id\n0.1234567890123456789\n");
    let output = dir.path().join("ids.xlsx");
    let options = ConvertOptions {
        fail_on_loss: false,
        ..strict()
    };

    let report = convert(&input, &output, &options, |_| {}).unwrap();

    assert_eq!(report.note_details.len(), 1);
    assert!(output.exists());
}

#[test]
fn a_clean_conversion_is_published_under_the_policy() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "clean.csv", "id\n1\n");
    let output = dir.path().join("clean.xlsx");

    let report = convert(&input, &output, &strict(), |_| {}).unwrap();

    assert!(report.notes.is_empty());
    assert!(output.exists());
}

#[test]
fn collapsed_empty_strings_are_refused_in_every_flat_format() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "empty.jsonl",
        "{\"id\":1,\"v\":\"\"}\n{\"id\":2,\"v\":null}\n",
    );
    for to in [OutputFormat::Csv, OutputFormat::Tsv, OutputFormat::Xlsx] {
        let output = dir.path().join(format!("out.{}", to.extension()));
        let options = ConvertOptions {
            to,
            fail_on_loss: true,
            ..Default::default()
        };

        let error = convert(&input, &output, &options, |_| {}).unwrap_err();

        assert!(
            matches!(&error, IqlebError::FidelityLoss { kinds, .. } if kinds == "emptyStringsAsNull"),
            "{to}: {error}"
        );
        assert!(!output.exists(), "{to}");
    }
}

#[test]
fn the_policy_is_off_by_default() {
    assert!(!ConvertOptions::default().fail_on_loss);
}
