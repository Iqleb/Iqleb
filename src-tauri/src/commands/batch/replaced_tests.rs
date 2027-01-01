use iqleb_core::OutputFormat;
use serde_json::json;

use super::*;
use crate::inputs::saving::SavingArgs;
use crate::known_folders::KnownFolders;

fn row(older_file: bool, csv: &str) -> serde_json::Value {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("orders.csv");
    std::fs::write(&input, csv).unwrap();
    if older_file {
        std::fs::write(dir.path().join("orders.json"), "older").unwrap();
    }
    let output = serde_json::from_value::<SavingArgs>(json!({ "onExisting": "replace" }))
        .unwrap()
        .checked(&KnownFolders::default())
        .unwrap()
        .single(&input, OutputFormat::Json);
    let options = ConvertOptions {
        to: OutputFormat::Json,
        ..ConvertOptions::default()
    };
    let sink = BatchSink {
        known: &KnownOutputs::default(),
        cancellation: &ConversionCancellation::new(),
        emit: &|_| {},
    };
    serde_json::to_value(sink.convert(0, "orders.csv".into(), &input, &output, &options)).unwrap()
}

#[test]
fn a_file_of_a_run_says_that_it_replaced_an_older_one() {
    let replaced = row(true, "a\n1\n");
    assert_eq!(replaced["ok"], true, "{replaced}");
    assert_eq!(replaced["replaced"], true, "{replaced}");
}

#[test]
fn a_file_of_a_run_says_nothing_when_it_replaced_none() {
    let written = row(false, "a\n1\n");
    assert_eq!(written["ok"], true, "{written}");
    assert_eq!(written.get("replaced"), None, "{written}");

    let failed = row(true, "");
    assert_eq!(failed["ok"], false, "{failed}");
    assert_eq!(failed.get("replaced"), None, "{failed}");
}
