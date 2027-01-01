use super::*;
use crate::inputs::saving::SavingArgs;
use crate::known_folders::KnownFolders;

#[test]
fn cancellation_registry_is_scoped_and_cleaned_up() {
    let active = ActiveConversions::default();
    let cancellation = ConversionCancellation::new();
    active
        .register("document-1", cancellation.clone())
        .expect("register operation");
    assert!(!cancellation.is_cancelled());
    assert!(active.cancel("document-1").expect("cancel operation"));
    assert!(cancellation.is_cancelled());

    active.finish("document-1");
    assert!(!active.cancel("document-1").expect("finished operation"));
}

#[test]
fn duplicate_and_unbounded_operation_ids_are_refused() {
    let active = ActiveConversions::default();
    active
        .register("same", ConversionCancellation::new())
        .expect("first registration");
    let duplicate = active
        .register("same", ConversionCancellation::new())
        .expect_err("duplicate registration");
    assert_eq!(duplicate.kind, "operation-in-progress");

    let invalid = active
        .register("", ConversionCancellation::new())
        .expect_err("empty operation id");
    assert_eq!(invalid.kind, "invalid-operation");
    assert!(active
        .register(
            &"x".repeat(MAX_OPERATION_ID_BYTES + 1),
            ConversionCancellation::new(),
        )
        .is_err());
}

#[test]
fn document_progress_payload_keeps_stage_pages_and_operation_id() {
    let payload = ProgressPayload {
        operation_id: "document-7".into(),
        rows: 2,
        percent: Some(2.0 / 3.0 * 100.0),
        stage: Some(ProgressStage::Document(PdfToDocxStage::Reflowing)),
        completed_pages: Some(2),
        total_pages: Some(2),
    };
    let json = serde_json::to_value(payload).expect("serialize progress");
    assert_eq!(json["operationId"], "document-7");
    assert_eq!(json["stage"], "reflowing");
    assert_eq!(json["completedPages"], 2);
    assert_eq!(json["totalPages"], 2);
}

#[test]
fn the_read_back_is_sent_as_a_stage_without_a_percentage() {
    let json = serde_json::to_value(ProgressPayload::checking("convert-1")).unwrap();
    assert_eq!(json["operationId"], "convert-1");
    assert_eq!(json["stage"], "checking");
    assert_eq!(json["percent"], serde_json::Value::Null);
}

#[test]
fn a_conversion_outcome_carries_its_notes_and_omits_an_empty_list() {
    let outcome = |notes: Vec<String>, note_details: Vec<NoteDetail>| ConvertOutcome {
        rows: 0,
        input_bytes: 2,
        output_bytes: 1,
        output_path: "logo.jpg".into(),
        document: None,
        notes,
        note_details,
        verification: None,
        duration_ms: 1,
        replaced: false,
    };
    let json = serde_json::to_value(outcome(
        vec!["Flattened transparency".into()],
        vec![NoteDetail::new(iqleb_core::NoteKind::TransparencyFlattened)],
    ))
    .expect("serialize outcome");
    assert_eq!(json["notes"], serde_json::json!(["Flattened transparency"]));
    assert_eq!(
        json["noteDetails"],
        serde_json::json!([{
            "kind": "transparencyFlattened",
            "key": null,
            "columns": [],
            "count": null,
        }])
    );
    let json = serde_json::to_value(outcome(Vec::new(), Vec::new())).expect("serialize outcome");
    assert!(json.get("notes").is_none(), "{json}");
    assert!(json.get("noteDetails").is_none(), "{json}");
}

#[test]
fn a_second_convert_while_one_runs_is_refused_and_writes_nothing() {
    let active = ActiveConversions::default();
    active
        .register("first", ConversionCancellation::new())
        .expect("register the first");

    let refusal = active
        .register("second", ConversionCancellation::new())
        .expect_err("a second conversion is refused");
    assert_eq!(refusal.kind, "conversion-running");
    assert!(refusal.fields.is_empty());
    let inputs = ["/data/orders.csv".to_string()];
    assert!(Run::start("second", &inputs, "parquet", [])
        .finished_one(&Err(refusal))
        .is_none());

    active.finish("first");
    active
        .register("second", ConversionCancellation::new())
        .expect("the next conversion starts once the first finished");
}

#[test]
fn a_finished_conversion_is_recorded_as_done_with_its_route_and_sizes() {
    let outcome = ConvertOutcome {
        rows: 1,
        input_bytes: 8,
        output_bytes: 5,
        output_path: "/data/orders.parquet".into(),
        document: None,
        notes: Vec::new(),
        note_details: Vec::new(),
        verification: Some(CheckLevel::Counts),
        duration_ms: 1,
        replaced: false,
    };
    let inputs = ["/data/orders.csv".to_string()];

    let stored = Run::start(
        "gui-1",
        &inputs,
        "parquet",
        codec_option(OutputFormat::Parquet, "zstd:3"),
    )
    .finished_one(&Ok(outcome))
    .expect("a finished conversion is recorded");

    assert_eq!(stored.id, "gui-1");
    assert_eq!(stored.name, "orders.csv");
    assert_eq!(
        (stored.from.as_str(), stored.to.as_str()),
        ("csv", "parquet")
    );
    assert_eq!(stored.status, crate::history::HistoryStatus::Done);
    assert_eq!(stored.outputs, ["/data/orders.parquet"]);
    assert_eq!(
        (stored.input_bytes, stored.output_bytes),
        (Some(8), Some(5))
    );
    assert_eq!(stored.options["codec"], "zstd:3");
    assert_eq!(stored.verification, Some(CheckLevel::Counts));
    assert!(stored.finished_at >= stored.started_at);
    assert!(stored.error.is_none());
    assert!(codec_option(OutputFormat::Csv, "zstd:3").is_none());
}

#[test]
fn every_sheet_or_page_in_one_pdf_is_recorded_as_a_combined_run() {
    let combined = Some(("mode", "combined".to_owned()));
    for whole in [r#"{"allSheets":true}"#, r#"{"allFrames":true}"#] {
        let pdf: PdfArgs = serde_json::from_str(whole).unwrap();
        assert_eq!(recorded_option(OutputFormat::Pdf, "zstd:3", &pdf), combined);
        assert_eq!(
            recorded_option(OutputFormat::Parquet, "zstd:3", &pdf),
            codec_option(OutputFormat::Parquet, "zstd:3")
        );
    }
    let one = PdfArgs::default();
    assert_eq!(recorded_option(OutputFormat::Pdf, "zstd:3", &one), None);
}

fn outcome_after(rule: &str, older: bool) -> serde_json::Value {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("orders.csv");
    std::fs::write(&input, "value\n777\n").unwrap();
    if older {
        std::fs::write(dir.path().join("orders.parquet"), "the older file").unwrap();
    }
    let saving: SavingArgs =
        serde_json::from_value(serde_json::json!({ "onExisting": rule })).unwrap();
    let saving = saving.checked(&KnownFolders::default()).unwrap();
    let reserved = saving.single(&input, OutputFormat::Parquet).unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Parquet,
        ..Default::default()
    };
    let published = crate::publish::convert_proved(
        &input,
        &reserved,
        &options,
        &ConversionCancellation::new(),
        |_| {},
        || {},
    )
    .unwrap();
    serde_json::to_value(ConvertOutcome::published(published, &reserved)).unwrap()
}

#[test]
fn the_outcome_says_replaced_only_under_replace_over_an_existing_file() {
    assert_eq!(outcome_after("replace", true)["replaced"], true);
    assert!(outcome_after("replace", false).get("replaced").is_none());
    assert!(outcome_after("number", true).get("replaced").is_none());
}

#[test]
fn a_preview_is_cancelled_by_its_id_by_the_next_one_and_by_a_conversion() {
    let active = ActiveConversions::default();
    let first = active.start_preview("preview-1").unwrap();
    assert!(!active.cancel("preview-2").unwrap());
    assert!(!first.is_cancelled());
    assert!(active.cancel("preview-1").unwrap());
    assert!(first.is_cancelled());

    let second = active.start_preview("preview-2").unwrap();
    let third = active.start_preview("preview-3").unwrap();
    assert!(second.is_cancelled());
    active.finish_preview("preview-2");
    assert!(!third.is_cancelled());
    active
        .register("document-1", ConversionCancellation::new())
        .unwrap();
    assert!(third.is_cancelled());
    assert!(active.start_preview("").is_err());
}
