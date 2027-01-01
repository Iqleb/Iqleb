use iqleb_core::{CsvOptions, NoteDetail, NoteKind, OutputFormat};

use super::*;

const MEMO: &str = "Dear team\nThe quarterly meeting moved to Monday\nPlease bring the reports\n";
const SEMI: &str = "name;qty\nwidget;5\ngadget;7\n";
const PRICES: &str = "name;price\nwidget;1,5\ngadget;2\n";
const RAGGED: &str = "name;qty\nwidget;5\ngadget;7;9\n";
const SEMICOLON_ADVICE: &str = "This file was read with ';' as its delimiter, because ';' recurs in its first lines where ',', the default for its extension, does not. To split it on ',' instead, set ',' as the delimiter in Text options.";

fn desktop_csv() -> CsvOptions {
    crate::commands::options::DialectArgs::default()
        .into_options()
        .expect("default dialect")
}

fn semicolon_detail() -> NoteDetail {
    NoteDetail {
        key: Some(";".into()),
        ..NoteDetail::new(NoteKind::SuggestedDelimiter)
    }
}

fn batch_row(name: &str, contents: &str, csv: CsvOptions) -> BatchFileOutcome {
    let dir = tempfile::tempdir().expect("temp dir");
    let input = dir.path().join(name);
    std::fs::write(&input, contents).expect("write input");
    let options = ConvertOptions {
        to: OutputFormat::Json,
        csv,
        ..ConvertOptions::default()
    };
    batch_outcome(
        0,
        name.to_owned(),
        &input,
        &dir.path().join("out.json"),
        &options,
    )
}

#[test]
fn a_prose_txt_row_follows_its_target_reader() {
    let tabular_row = batch_row("memo.txt", MEMO, CsvOptions::default());
    assert!(tabular_row.ok);
    assert_eq!(
        tabular_row.note_details,
        [NoteDetail::new(NoteKind::NonTabular)]
    );

    let dir = tempfile::tempdir().expect("temp dir");
    let input = dir.path().join("memo.txt");
    std::fs::write(&input, MEMO).expect("write input");
    let options = ConvertOptions {
        to: OutputFormat::Docx,
        ..ConvertOptions::default()
    };
    let doc_row = batch_outcome(
        0,
        "memo.txt".to_owned(),
        &input,
        &dir.path().join("out.docx"),
        &options,
    );
    assert!(doc_row.ok);
    assert!(doc_row.document.is_some());
    assert!(doc_row.note_details.is_empty());
}

#[test]
fn a_semicolon_csv_row_advises_its_delimiter() {
    let row = batch_row("semi.csv", SEMI, desktop_csv());
    assert!(row.ok);
    assert_eq!(row.notes, [SEMICOLON_ADVICE]);
    assert_eq!(row.note_details, [semicolon_detail()]);
}

#[test]
fn a_decimal_comma_semicolon_csv_row_converts_with_the_detected_delimiter() {
    let row = batch_row("prices.csv", PRICES, desktop_csv());
    assert!(row.ok, "{:?}", row.error);
    assert_eq!(row.notes, [SEMICOLON_ADVICE]);
    assert_eq!(row.note_details, [semicolon_detail()]);
}

#[test]
fn a_failed_semicolon_csv_row_still_advises_its_delimiter() {
    let row = batch_row("ragged.csv", RAGGED, desktop_csv());
    assert!(!row.ok);
    assert!(row.error.is_some());
    assert_eq!(row.notes, [SEMICOLON_ADVICE]);
    assert_eq!(row.note_details, [semicolon_detail()]);
    assert_eq!((row.input_bytes, row.output_bytes), (None, None));
}

#[test]
fn a_chosen_comma_restores_the_extensions_split_without_advice() {
    let csv = CsvOptions {
        delimiter: Some(b','),
        ..desktop_csv()
    };
    let row = batch_row("prices.csv", PRICES, csv);
    assert!(!row.ok);
    assert!(row.notes.is_empty(), "{:?}", row.notes);
}

#[test]
fn a_comma_csv_row_carries_no_advice() {
    let row = batch_row("plain.csv", "name,qty\nwidget,5\n", CsvOptions::default());
    assert!(row.ok);
    assert!(row.notes.is_empty(), "{:?}", row.notes);
    assert!(row.note_details.is_empty(), "{:?}", row.note_details);
}

#[test]
fn a_converted_row_reports_its_input_and_output_sizes() {
    let row = batch_row("plain.csv", "name,qty\nwidget,5\n", CsvOptions::default());
    assert!(row.ok);
    assert_eq!(row.input_bytes, Some(18));
    assert!(row.output_bytes.is_some_and(|bytes| bytes > 0));

    let json = serde_json::to_value(&row).unwrap();
    assert_eq!(json["inputBytes"], 18);
    assert!(json.get("noteDetails").is_none());
}

#[test]
fn a_structured_engine_note_reaches_the_row() {
    let dir = tempfile::tempdir().expect("temp dir");
    let input = dir.path().join("api.json");
    std::fs::write(&input, r#"{"meta": null, "data": [{"id": 1}]}"#).expect("write input");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..ConvertOptions::default()
    };
    let row = batch_outcome(
        0,
        "api.json".to_owned(),
        &input,
        &dir.path().join("out.csv"),
        &options,
    );
    assert!(row.ok, "{:?}", row.error);
    assert_eq!(
        row.note_details,
        [NoteDetail {
            key: Some("data".into()),
            ..NoteDetail::new(NoteKind::JsonWrapper)
        }]
    );
    assert_eq!(
        serde_json::to_value(&row).unwrap()["noteDetails"][0]["kind"],
        "jsonWrapper"
    );
}

#[test]
fn a_chosen_delimiter_silences_the_advice() {
    let csv = CsvOptions {
        delimiter: Some(b';'),
        ..CsvOptions::default()
    };
    let row = batch_row("prices.csv", PRICES, csv);
    assert!(row.ok);
    assert!(row.notes.is_empty(), "{:?}", row.notes);
}

fn registry_is_clear(active: &ActiveConversions, operation_id: &str) -> bool {
    active
        .register(operation_id, ConversionCancellation::new())
        .is_ok()
}

#[test]
fn a_finished_run_leaves_the_registry_clear() {
    let active = ActiveConversions::default();
    let result = tauri::async_runtime::block_on(run_registered(&active, "run-ok", |token| {
        assert!(!token.is_cancelled());
        Ok(7)
    }));
    assert_eq!(result.expect("run result"), 7);
    assert!(registry_is_clear(&active, "run-ok"));
}

#[test]
fn a_failed_run_leaves_the_registry_clear() {
    let active = ActiveConversions::default();
    let result = tauri::async_runtime::block_on(run_registered::<()>(&active, "run-err", |_| {
        Err(internal_error("planning failed"))
    }));
    assert!(result.is_err());
    assert!(registry_is_clear(&active, "run-err"));
}

#[test]
fn a_panicking_run_leaves_the_registry_clear() {
    let active = ActiveConversions::default();
    let result = tauri::async_runtime::block_on(run_registered::<()>(&active, "run-panic", |_| {
        panic!("worker crashed")
    }));
    assert!(result.is_err());
    assert!(registry_is_clear(&active, "run-panic"));
}

#[test]
fn a_run_with_a_duplicate_or_invalid_operation_id_is_refused_before_it_starts() {
    let active = ActiveConversions::default();
    active
        .register("busy", ConversionCancellation::new())
        .expect("first registration");
    let duplicate = tauri::async_runtime::block_on(run_registered::<()>(&active, "busy", |_| {
        panic!("must not run")
    }))
    .expect_err("duplicate id");
    assert_eq!(duplicate.kind, "operation-in-progress");
    let invalid = tauri::async_runtime::block_on(run_registered::<()>(&active, "", |_| {
        panic!("must not run")
    }))
    .expect_err("empty id");
    assert_eq!(invalid.kind, "invalid-operation");
}

#[cfg(unix)]
#[test]
fn a_fifo_in_a_batch_is_a_failed_row_and_the_next_file_still_converts() {
    use crate::inputs::special_file_tests::{make_fifo, within};

    let dir = tempfile::tempdir().expect("temp dir");
    let fifo = make_fifo(dir.path(), "pipe.csv");
    let good = dir.path().join("ok.csv");
    std::fs::write(&good, "a,b\n1,x\n").expect("write input");
    let options = ConvertOptions {
        to: OutputFormat::Json,
        ..ConvertOptions::default()
    };
    let run = move |input: std::path::PathBuf, name: &'static str| {
        let output = input.with_extension("json");
        batch_outcome(0, name.to_owned(), &input, &output, &options)
    };

    let (failed, converted) = within(move || (run.clone()(fifo, "pipe.csv"), run(good, "ok.csv")));

    assert!(!failed.ok);
    assert_eq!(failed.error.expect("error").kind, "io");
    assert!(converted.ok);
}

#[test]
fn a_tsv_or_psv_row_names_its_own_delimiter_as_the_way_back() {
    let tsv = batch_row("comma.tsv", "a,b\n1,2\n", desktop_csv());
    assert!(tsv.ok, "{:?}", tsv.error);
    assert_eq!(tsv.notes, ["This file was read with ',' as its delimiter, because ',' recurs in its first lines where '\\t', the default for its extension, does not. To split it on '\\t' instead, set '\\t' as the delimiter in Text options."]);
    let psv = batch_row("semi.psv", SEMI, desktop_csv());
    assert!(psv.ok, "{:?}", psv.error);
    assert_eq!(psv.notes, ["This file was read with ';' as its delimiter, because ';' recurs in its first lines where '|', the default for its extension, does not. To split it on '|' instead, set '|' as the delimiter in Text options."]);
}

#[test]
fn a_converted_batch_row_carries_its_check_and_duration() {
    let row = batch_row(
        "orders.csv",
        "id,city
1,Homs
",
        desktop_csv(),
    );
    assert!(row.ok);
    assert_eq!(row.verification, Some(CheckLevel::Counts));
    assert!(row.duration_ms.is_some_and(|ms| ms > 0));
}

#[test]
fn a_folder_run_caps_the_stored_outputs_and_keeps_the_last_one_and_their_count() {
    let cap = crate::history::HISTORY_PATHS_CAP;
    let outcomes: Vec<BatchFileOutcome> = (0..cap + 5)
        .map(|index| BatchFileOutcome {
            ok: true,
            output_path: Some(format!("/data/out/{index}.parquet")),
            error: None,
            ..BatchFileOutcome::failed(
                index,
                format!("/data/in/{index}.csv"),
                Vec::new(),
                crate::error::internal_error("unused"),
            )
        })
        .collect();
    let done = crate::history::Run::start("gui-6", &["/data/in".to_string()], "parquet", [])
        .finished_many(&Ok(outcomes))
        .unwrap();
    assert_eq!(done.status, crate::history::HistoryStatus::Done);
    assert_eq!(done.output_count, cap + 5);
    assert_eq!(done.outputs.len(), cap);
    assert_eq!(
        done.outputs[cap - 2..],
        ["/data/out/48.parquet", "/data/out/54.parquet"]
    );
}

#[test]
fn a_stored_run_does_not_count_the_files_it_left_out() {
    let stored = |states: &[(bool, bool)]| {
        let outcomes = states.iter().enumerate().map(|(index, &(ok, skipped))| {
            let input = format!("/data/in/{index}.csv");
            let error = crate::error::internal_error("unused");
            BatchFileOutcome {
                ok,
                skipped,
                ..BatchFileOutcome::failed(index, input, Vec::new(), error)
            }
        });
        let entry = crate::history::Run::start("gui-8", &["/data/in".to_string()], "parquet", [])
            .finished_many(&Ok(outcomes.collect()))
            .unwrap();
        (entry.status, entry.input_count, entry.failed_count)
    };
    let (converted, failed, left_out) = ((true, false), (false, false), (false, true));

    assert_eq!(
        stored(&[converted, failed, left_out]),
        (crate::history::HistoryStatus::Failed, 2, 1)
    );
    assert_eq!(
        stored(&[left_out]),
        (crate::history::HistoryStatus::Done, 0, 0)
    );
}

#[test]
fn a_rolled_back_fan_out_keeps_a_file_that_replaced_an_older_one() {
    let dir = tempfile::tempdir().expect("temp dir");
    let input = dir.path().join("in.csv");
    std::fs::write(&input, "name,qty\nwidget,5\n").expect("write input");
    let output = dir.path().join("out.json");
    let options = ConvertOptions {
        to: OutputFormat::Json,
        ..ConvertOptions::default()
    };
    let error = crate::error::internal_error("a sibling failed");

    let row = batch_outcome(0, "in.csv".to_owned(), &input, &output, &options);
    let kept = row.rolled_back(&error, true);
    assert!(kept.ok && output.is_file());
    let removed = kept.rolled_back(&error, false);
    assert!(!removed.ok && !output.exists());
}
