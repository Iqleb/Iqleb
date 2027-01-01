use iqleb_core::{convert, ConvertOptions, IqlebError, NoteDetail, OutputFormat};

use super::support::{convert_file, numeric, single, write, Variable};

const ONE: [u8; 8] = [0x41, 0x10, 0, 0, 0, 0, 0, 0];

fn left_out(details: &[NoteDetail]) -> Vec<(Vec<String>, Option<u64>)> {
    details
        .iter()
        .filter(|detail| detail.kind.code() == "labelsLeftOut")
        .map(|detail| (detail.columns.clone(), detail.count))
        .collect()
}

fn strict(to: OutputFormat) -> ConvertOptions {
    ConvertOptions {
        to,
        fail_on_loss: true,
        ..Default::default()
    }
}

#[test]
fn variable_labels_are_a_loss_only_where_the_target_cannot_hold_them() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = single(
        vec![
            Variable {
                label: "Patient age",
                ..numeric("AGE", 8)
            },
            numeric("WEIGHT", 8),
        ],
        vec![vec![ONE.to_vec(), ONE.to_vec()]],
    );
    let input = write(dir.path(), "visit.xpt", &bytes);
    for to in [OutputFormat::Csv, OutputFormat::Xlsx, OutputFormat::Json] {
        let output = input.with_extension(to.extension());
        let error = convert(&input, &output, &strict(to), |_| {}).unwrap_err();
        assert!(
            matches!(&error, IqlebError::FidelityLoss { kinds, .. } if kinds == "labelsLeftOut"),
            "{to}: {error}"
        );
        assert!(!output.exists(), "{to}");
        let (_, report) = convert_file(&input, to).unwrap();
        assert_eq!(
            left_out(&report.note_details),
            [(vec!["AGE".to_owned()], Some(1))],
            "{to}"
        );
        let text = report.notes.join("\n");
        assert!(
            !text.contains("are kept as column metadata"),
            "{to}: {text}"
        );
    }
    for to in [OutputFormat::Parquet, OutputFormat::Arrow] {
        let output = input.with_extension(to.extension());
        let report = convert(&input, &output, &strict(to), |_| {}).unwrap();
        assert_eq!(left_out(&report.note_details), [], "{to}");
    }
}

#[test]
fn a_display_format_without_a_label_is_no_loss() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = single(
        vec![Variable {
            format: "DATE",
            format_width: 9,
            ..numeric("DAY", 8)
        }],
        vec![vec![ONE.to_vec()]],
    );
    let input = write(dir.path(), "days.xpt", &bytes);
    let output = dir.path().join("days.csv");
    let report = convert(&input, &output, &strict(OutputFormat::Csv), |_| {}).unwrap();
    assert_eq!(left_out(&report.note_details), []);
}
