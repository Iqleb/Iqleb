use std::sync::Arc;

use arrow::array::{Float64Array, RecordBatch};
use arrow::datatypes::{DataType, Field, Schema};
use arrow::ipc::writer::FileWriter;
use iqleb_core::{convert, ConvertOptions, ConvertReport, OutputFormat};

fn json_reports(batches: &[&[f64]]) -> [ConvertReport; 2] {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.arrow");
    let schema = Arc::new(Schema::new(vec![Field::new("v", DataType::Float64, true)]));
    let mut writer = FileWriter::try_new(std::fs::File::create(&input).unwrap(), &schema).unwrap();
    for values in batches {
        let column = Arc::new(Float64Array::from(values.to_vec()));
        writer
            .write(&RecordBatch::try_new(schema.clone(), vec![column]).unwrap())
            .unwrap();
    }
    writer.finish().unwrap();
    [OutputFormat::Json, OutputFormat::Jsonl].map(|to| {
        let output = input.with_extension(to.extension());
        let options = ConvertOptions {
            to,
            ..Default::default()
        };
        convert(&input, &output, &options, |_| {}).unwrap()
    })
}

#[test]
fn an_empty_batch_after_rows_does_not_make_the_table_empty() {
    for report in json_reports(&[&[1.5], &[]]) {
        assert_eq!(report.notes, Vec::<String>::new());
    }
}

#[test]
fn non_finite_floats_are_counted_over_every_batch() {
    for report in json_reports(&[&[f64::NAN, f64::INFINITY], &[1.5], &[f64::NEG_INFINITY]]) {
        assert_eq!(report.note_details[0].count, Some(3), "{:?}", report.notes);
    }
}
