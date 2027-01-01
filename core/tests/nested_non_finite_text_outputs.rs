use crate::common::ipc_file::ipc_file;
use crate::common::nested_floats::{floats, nested_columns};
use crate::common::options::options_for;
use crate::common::parquet_footer::parquet_bytes;
use arrow::array::{ArrayRef, ListArray, RecordBatch, StructArray};
use arrow::buffer::{NullBuffer, OffsetBuffer};
use arrow::datatypes::{DataType, Field, Float64Type};
use arrow::ipc::writer::FileWriter;
use iqleb_core::{convert, ConvertOptions, ConvertReport, IqlebError, NoteKind, OutputFormat};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const JSON_OUTPUTS: [(OutputFormat, &str); 2] = [
    (OutputFormat::Json, "out.json"),
    (OutputFormat::Jsonl, "out.jsonl"),
];

const TEXT_OUTPUTS: [(OutputFormat, &str); 6] = [
    (OutputFormat::Csv, "out.csv"),
    (OutputFormat::Tsv, "out.tsv"),
    (OutputFormat::Psv, "out.psv"),
    (OutputFormat::DelimitedText, "out.txt"),
    (OutputFormat::Xlsx, "out.xlsx"),
    (OutputFormat::Ods, "out.ods"),
];

pub(super) fn parquet_input(dir: &Path, columns: Vec<(&str, ArrayRef)>) -> PathBuf {
    let batch = RecordBatch::try_from_iter(columns).unwrap();
    let input = dir.join("in.parquet");
    std::fs::write(&input, parquet_bytes(&batch, None)).unwrap();
    input
}

fn run(input: &Path, dir: &Path, to: OutputFormat, name: &str) -> ConvertReport {
    let options = options_for(to);
    convert(input, &dir.join(name), &options, |_| {}).unwrap()
}

fn details(report: &ConvertReport, kind: NoteKind) -> Vec<(Vec<String>, Option<u64>)> {
    report
        .note_details
        .iter()
        .filter(|d| d.kind == kind)
        .map(|d| (d.columns.clone(), d.count))
        .collect()
}

#[test]
fn nested_non_finite_cells_add_one_note_per_text_output() {
    let dir = tempfile::tempdir().unwrap();
    let input = parquet_input(dir.path(), nested_columns());
    for (to, name) in TEXT_OUTPUTS {
        let report = run(&input, dir.path(), to, name);
        assert_eq!(
            details(&report, NoteKind::NonFiniteAsText),
            vec![(
                ["lst", "large", "fixed", "st", "map"]
                    .map(String::from)
                    .to_vec(),
                Some(2 + 2 + 3 + 2 + 2)
            )],
            "{name}: {:?}",
            report.note_details
        );
        assert!(
            report.notes.iter().any(|note| {
                note.contains("'lst' (2), 'large' (2), 'fixed' (3), 'st' (2), 'map' (2)")
                    && note.contains("inside nested values")
            }),
            "{name}: {:?}",
            report.notes
        );
        assert_eq!(
            report
                .notes
                .iter()
                .filter(|note| note.contains("NaN or infinite"))
                .count(),
            1,
            "{name}: {:?}",
            report.notes
        );
    }
}

#[test]
fn fail_on_loss_refuses_nested_non_finite_cells_in_text_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let input = parquet_input(dir.path(), nested_columns().into_iter().take(1).collect());
    for (to, name) in TEXT_OUTPUTS {
        let output = dir.path().join(name);
        let options = ConvertOptions {
            to,
            fail_on_loss: true,
            ..Default::default()
        };
        let error = convert(&input, &output, &options, |_| {}).unwrap_err();
        assert!(
            matches!(&error, IqlebError::FidelityLoss { kinds, .. } if kinds == "nonFiniteAsText"),
            "{name}: {error}"
        );
        assert!(!output.exists(), "{name}");
    }
}

#[test]
fn delimited_output_keeps_its_bytes_and_counts_only_nested_cells() {
    let dir = tempfile::tempdir().unwrap();
    let mut columns = nested_columns().into_iter().take(1).collect::<Vec<_>>();
    columns.insert(0, ("top", floats(vec![Some(f64::NAN), None, None, None])));
    let input = parquet_input(dir.path(), columns);
    let report = run(&input, dir.path(), OutputFormat::Csv, "out.csv");
    assert_eq!(
        details(&report, NoteKind::NonFiniteAsText),
        vec![(vec!["lst".to_string()], Some(2))]
    );
    let text = std::fs::read_to_string(dir.path().join("out.csv")).unwrap();
    assert!(text.starts_with("top,lst\nNaN,[1.0]\n,"), "{text}");
    assert!(text.contains("\"[\"\"NaN\"\",null]\""), "{text}");
}

#[test]
fn spreadsheet_top_level_floats_keep_their_own_note() {
    let dir = tempfile::tempdir().unwrap();
    let mut columns = nested_columns().into_iter().take(1).collect::<Vec<_>>();
    columns.insert(0, ("top", floats(vec![Some(f64::NAN), None, None, None])));
    let input = parquet_input(dir.path(), columns);
    for (to, name) in [
        (OutputFormat::Xlsx, "out.xlsx"),
        (OutputFormat::Ods, "out.ods"),
    ] {
        let report = run(&input, dir.path(), to, name);
        assert_eq!(
            details(&report, NoteKind::NonFiniteAsText),
            vec![(vec!["lst".to_string()], Some(2))],
            "{name}"
        );
        assert_eq!(
            details(&report, NoteKind::NonFiniteEmptied),
            vec![(vec!["top".to_string()], Some(1))],
            "{name}"
        );
    }
}

#[test]
fn nested_finite_floats_and_structural_outputs_add_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let list: ArrayRef = Arc::new(ListArray::from_iter_primitive::<Float64Type, _, _>(vec![
        Some(vec![Some(1.0), None]),
        None,
    ]));
    let finite = parquet_input(dir.path(), vec![("lst", list)]);
    for (to, name) in TEXT_OUTPUTS.into_iter().chain(JSON_OUTPUTS) {
        let report = run(&finite, dir.path(), to, name);
        assert!(report.notes.is_empty(), "{name}: {:?}", report.notes);
    }
    let nested = parquet_input(dir.path(), nested_columns());
    for (to, name) in [
        (OutputFormat::Parquet, "out.parquet"),
        (OutputFormat::Arrow, "out.arrow"),
    ] {
        let report = run(&nested, dir.path(), to, name);
        assert!(
            details(&report, NoteKind::NonFiniteAsText).is_empty(),
            "{name}: {:?}",
            report.notes
        );
    }
}

#[test]
fn non_finite_values_under_null_slots_are_not_counted() {
    let dir = tempfile::tempdir().unwrap();
    let item = Arc::new(Field::new("item", DataType::Float64, true));
    let list: ArrayRef = Arc::new(ListArray::new(
        item,
        OffsetBuffer::from_lengths([1, 1, 1]),
        floats(vec![Some(1.0), Some(f64::NAN), Some(f64::NAN)]),
        Some(NullBuffer::from(vec![true, false, true])),
    ));
    let strukt: ArrayRef = Arc::new(StructArray::new(
        vec![Field::new("x", DataType::Float64, true)].into(),
        vec![floats(vec![Some(f64::NAN), Some(f64::NAN), Some(2.0)])],
        Some(NullBuffer::from(vec![true, false, true])),
    ));
    let batch = RecordBatch::try_from_iter(vec![("lst", list), ("st", strukt)]).unwrap();
    let input = dir.path().join("in.arrow");
    std::fs::write(&input, ipc_file(&batch)).unwrap();
    for (to, name) in TEXT_OUTPUTS.into_iter().chain(JSON_OUTPUTS) {
        let report = run(&input, dir.path(), to, name);
        assert_eq!(
            details(&report, NoteKind::NonFiniteAsText),
            vec![(vec!["lst".to_string(), "st".to_string()], Some(2))],
            "{name}: {:?}",
            report.note_details
        );
    }
}

#[test]
fn counts_add_up_across_batches() {
    let dir = tempfile::tempdir().unwrap();
    let batch = |values: Vec<Option<Vec<Option<f64>>>>| {
        let list: ArrayRef = Arc::new(ListArray::from_iter_primitive::<Float64Type, _, _>(values));
        RecordBatch::try_from_iter(vec![("lst", list)]).unwrap()
    };
    let first = batch(vec![Some(vec![Some(f64::NAN)]), Some(vec![Some(1.0)])]);
    let second = batch(vec![Some(vec![Some(f64::INFINITY), Some(f64::NAN)])]);
    let input = dir.path().join("in.arrow");
    let mut writer = FileWriter::try_new(File::create(&input).unwrap(), &first.schema()).unwrap();
    writer.write(&first).unwrap();
    writer.write(&second).unwrap();
    writer.finish().unwrap();
    for (to, name) in TEXT_OUTPUTS {
        let report = run(&input, dir.path(), to, name);
        assert_eq!(
            details(&report, NoteKind::NonFiniteAsText),
            vec![(vec!["lst".to_string()], Some(3))],
            "{name}"
        );
    }
}

#[test]
fn json_outputs_keep_their_own_wording() {
    let dir = tempfile::tempdir().unwrap();
    let input = parquet_input(dir.path(), nested_columns().into_iter().take(1).collect());
    for (to, name) in JSON_OUTPUTS {
        let report = run(&input, dir.path(), to, name);
        assert!(
            report.notes.iter().any(|note| {
                note.contains("so a reader sees those columns as text")
                    && !note.contains("inside nested values")
            }),
            "{name}: {:?}",
            report.notes
        );
    }
}
