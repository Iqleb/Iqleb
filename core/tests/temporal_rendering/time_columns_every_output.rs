use super::support::*;
use crate::common::options::options_for;
use arrow::array::{
    ArrayRef, Time32MillisecondArray, Time32SecondArray, Time64MicrosecondArray,
    Time64NanosecondArray,
};
use iqleb_core::{convert, inspect, OutputFormat};
use std::sync::Arc;

const TABULAR_OUTPUTS: [OutputFormat; 14] = [
    OutputFormat::Parquet,
    OutputFormat::Arrow,
    OutputFormat::Csv,
    OutputFormat::Tsv,
    OutputFormat::Psv,
    OutputFormat::DelimitedText,
    OutputFormat::Json,
    OutputFormat::Jsonl,
    OutputFormat::Msgpack,
    OutputFormat::Bson,
    OutputFormat::Cbor,
    OutputFormat::Xlsx,
    OutputFormat::Ods,
    OutputFormat::Markdown,
];

fn time_columns() -> Vec<(ArrayRef, &'static str)> {
    vec![
        (
            Arc::new(Time32SecondArray::from(vec![Some(3_661), None])),
            "01:01:01",
        ),
        (
            Arc::new(Time32MillisecondArray::from(vec![Some(3_661_005), None])),
            "01:01:01.005",
        ),
        (
            Arc::new(Time64MicrosecondArray::from(vec![
                Some(3_661_000_005),
                None,
            ])),
            "01:01:01.000005",
        ),
        (
            Arc::new(Time64NanosecondArray::from(vec![
                Some(3_661_000_000_005),
                None,
            ])),
            "01:01:01.000000005",
        ),
    ]
}

#[test]
fn time_columns_inspect_as_text_and_convert_to_every_tabular_output() {
    for kind in [Binary::Arrow, Binary::Parquet] {
        for (array, _) in time_columns() {
            let dir = tempfile::tempdir().expect("test directory");
            let input = fixture(dir.path(), kind, &[id_and_time(array)]);
            let info = inspect(&input, None).expect("inspect time fixture");
            let types: Vec<_> = info
                .columns
                .iter()
                .map(|c| (c.name.as_str(), c.ui_type.to_string()))
                .collect();
            assert_eq!(
                types,
                [("id", "integer".to_string()), ("t", "string".to_string())]
            );
            for to in TABULAR_OUTPUTS {
                if to.extension() == input.extension().and_then(|e| e.to_str()).unwrap_or("") {
                    continue;
                }
                let output = dir.path().join(format!("out.{}", to.extension()));
                convert(&input, &output, &options_for(to), |_| {})
                    .unwrap_or_else(|e| panic!("{to:?} refused a time column: {e}"));
                assert!(output.metadata().expect("output exists").len() > 0);
            }
        }
    }
}

#[test]
fn time_columns_keep_their_clock_text_in_csv_and_jsonl() {
    for kind in [Binary::Arrow, Binary::Parquet] {
        for (array, text) in time_columns() {
            for (to, expected) in [
                (OutputFormat::Csv, format!("1,{text}\n2,\n")),
                (OutputFormat::Jsonl, format!("\"t\":\"{text}\"")),
            ] {
                let dir = tempfile::tempdir().expect("test directory");
                let input = fixture(dir.path(), kind, &[id_and_time(array.clone())]);
                let output = dir.path().join(format!("out.{}", to.extension()));
                convert(&input, &output, &options_for(to), |_| {}).expect("convert time column");
                let body = std::fs::read_to_string(&output).expect("read output");
                assert!(body.contains(&expected), "{to:?}: {body}");
            }
        }
    }
}

#[test]
fn time_columns_to_document_outputs_are_refused_not_panicked() {
    for kind in [Binary::Arrow, Binary::Parquet] {
        for (array, _) in time_columns() {
            let (error, _) = refusal_from(kind, &[id_and_time(array.clone())], OutputFormat::Html);
            assert!(error.to_string().contains("isn't supported"), "{error}");
        }
    }
}
