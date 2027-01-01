use std::path::{Path, PathBuf};

use iqleb_core::{convert, ConvertOptions, ConvertReport, IqlebError, OutputFormat};

use super::support::{column, convert_file, fixture, old_file, write};

const WITHOUT_LABELS: [OutputFormat; 10] = [
    OutputFormat::Csv,
    OutputFormat::Tsv,
    OutputFormat::Psv,
    OutputFormat::Json,
    OutputFormat::Jsonl,
    OutputFormat::Msgpack,
    OutputFormat::Bson,
    OutputFormat::Cbor,
    OutputFormat::Xlsx,
    OutputFormat::Ods,
];

fn labelled(dir: &Path) -> PathBuf {
    let input = dir.join("survey.dta");
    std::fs::copy(fixture("labelled_118_le.dta"), &input).unwrap();
    input
}

fn left_out(report: &ConvertReport) -> Vec<(Vec<String>, Option<u64>)> {
    report
        .note_details
        .iter()
        .filter(|detail| detail.kind.code() == "labelsLeftOut")
        .map(|detail| (detail.columns.clone(), detail.count))
        .collect()
}

fn strict(input: &Path, to: OutputFormat) -> Result<ConvertReport, IqlebError> {
    let options = ConvertOptions {
        to,
        fail_on_loss: true,
        ..Default::default()
    };
    let output = input.with_extension(to.extension());
    convert(input, &output, &options, |_| {})
}

#[test]
fn a_target_without_column_labels_names_the_columns_that_lose_them() {
    let dir = tempfile::tempdir().unwrap();
    let input = labelled(dir.path());
    let columns = vec!["sex".to_owned(), "grade".to_owned()];
    for to in WITHOUT_LABELS {
        let (_, report) = convert_file(&input, to).unwrap();
        assert_eq!(left_out(&report), [(columns.clone(), Some(2))], "{to}");
        let text = report.notes.join("\n");
        assert!(
            text.contains("Left out the labels of 2 columns ('sex', 'grade')"),
            "{to}: {text}"
        );
        assert!(!text.contains("labels are kept"), "{to}: {text}");
        assert!(
            !text.contains("are kept as column metadata"),
            "{to}: {text}"
        );
    }
}

#[test]
fn fail_on_loss_refuses_to_leave_labels_out_and_writes_no_file() {
    let dir = tempfile::tempdir().unwrap();
    let input = labelled(dir.path());
    for to in WITHOUT_LABELS {
        let error = strict(&input, to).unwrap_err();
        assert!(
            matches!(&error, IqlebError::FidelityLoss { kinds, .. } if kinds == "labelsLeftOut"),
            "{to}: {error}"
        );
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1, "{to}");
    }
}

#[test]
fn parquet_and_arrow_keep_the_labels_and_a_later_csv_loses_them() {
    let dir = tempfile::tempdir().unwrap();
    let input = labelled(dir.path());
    for to in [OutputFormat::Parquet, OutputFormat::Arrow] {
        let report = strict(&input, to).unwrap();
        assert_eq!(left_out(&report), [], "{to}");
        let kept = input.with_extension(to.extension());
        let (_, report) = convert_file(&kept, OutputFormat::Csv).unwrap();
        assert_eq!(left_out(&report).len(), 1, "{to}");
    }
}

#[test]
fn a_file_without_labels_converts_under_fail_on_loss() {
    let dir = tempfile::tempdir().unwrap();
    let file = old_file(
        vec![column(251, "answer", "%8.0g", "")],
        vec![vec![1], vec![2]],
    );
    let input = write(dir.path(), "plain.dta", &file.bytes());
    for to in WITHOUT_LABELS {
        let report = strict(&input, to).unwrap_or_else(|error| panic!("{to}: {error}"));
        assert_eq!(left_out(&report), [], "{to}");
    }
}
