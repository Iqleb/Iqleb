use std::sync::{Arc, Barrier};

use super::*;
use crate::error::AppErrorKind;
use crate::known_inputs::InputLookup;
use crate::known_outputs::OutputLookup;

fn entry(id: &str, status: HistoryStatus) -> HistoryEntry {
    HistoryEntry {
        id: id.into(),
        name: "orders.csv".into(),
        inputs: vec!["/data/orders.csv".into()],
        input_count: 1,
        outputs: vec!["/data/orders.parquet".into()],
        output_count: 1,
        failed_count: 0,
        from: "csv".into(),
        to: "parquet".into(),
        status,
        started_at: 1,
        finished_at: 2,
        duration_ms: 1,
        input_bytes: Some(10),
        output_bytes: Some(5),
        error: None,
        options: BTreeMap::new(),
        verification: None,
    }
}

fn store() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.json");
    (dir, path)
}

fn ids(path: &Path) -> Vec<String> {
    load(path).into_iter().map(|entry| entry.id).collect()
}

fn file_names(dir: &Path) -> Vec<String> {
    let mut names = crate::test_support::file_names(dir);
    names.retain(|name| !name.ends_with(".lock"));
    names
}

fn run(inputs: &[&str]) -> Run {
    let inputs: Vec<String> = inputs.iter().map(|input| input.to_string()).collect();
    Run::start(
        "gui-1",
        &inputs,
        "PARQUET",
        [("codec", "zstd:3".to_string())],
    )
}

fn cancelled() -> AppError {
    AppError::from(iqleb_core::IqlebError::Cancelled {
        path: "/data/orders.csv".into(),
        stage: "queue",
    })
}

#[test]
fn a_missing_file_is_an_empty_history_and_the_newest_entry_comes_first() {
    let (_dir, path) = store();
    assert!(load(&path).is_empty());

    assert!(append(&path, entry("first", HistoryStatus::Done)).unwrap());
    assert!(append(&path, entry("second", HistoryStatus::Failed)).unwrap());

    assert_eq!(ids(&path), ["second", "first"]);
    assert_eq!(load(&path)[1], entry("first", HistoryStatus::Done));
}

#[test]
fn the_file_never_holds_more_than_the_cap_and_drops_the_oldest() {
    let (_dir, path) = store();
    let full: Vec<HistoryEntry> = (0..HISTORY_CAP)
        .map(|index| entry(&format!("old-{index}"), HistoryStatus::Done))
        .collect();
    write_unlocked(&path, &full).unwrap();

    append(&path, entry("new", HistoryStatus::Done)).unwrap();

    let stored = ids(&path);
    assert_eq!(stored.len(), HISTORY_CAP);
    assert_eq!(stored[0], "new");
    assert_eq!(stored[HISTORY_CAP - 1], format!("old-{}", HISTORY_CAP - 2));
    let file: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(file["entries"].as_array().unwrap().len(), HISTORY_CAP);
}

#[test]
fn a_write_replaces_the_file_whole_and_leaves_no_staging_file() {
    let (dir, path) = store();
    append(&path, entry("first", HistoryStatus::Done)).unwrap();
    append(&path, entry("second", HistoryStatus::Done)).unwrap();

    assert_eq!(file_names(dir.path()), ["history.json"]);
    let file: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(file["schemaVersion"], 1);
    assert_eq!(file["entries"].as_array().unwrap().len(), 2);
    assert_eq!(file["entries"][0]["durationMs"], 1);
}

#[test]
fn an_entry_that_does_not_parse_is_skipped_and_the_rest_are_kept() {
    let (_dir, path) = store();
    let file = serde_json::json!({
        "schemaVersion": 1,
        "entries": [entry("kept", HistoryStatus::Done), { "id": 4 }],
    });
    std::fs::write(&path, serde_json::to_vec(&file).unwrap()).unwrap();

    assert_eq!(ids(&path), ["kept"]);
}

#[test]
fn a_file_from_a_newer_version_is_read_and_never_written() {
    let (dir, path) = store();
    let file = serde_json::json!({
        "schemaVersion": 2,
        "entries": [entry("theirs", HistoryStatus::Done)],
        "later": true,
    });
    let bytes = serde_json::to_vec(&file).unwrap();
    std::fs::write(&path, &bytes).unwrap();

    assert_eq!(ids(&path), ["theirs"]);
    assert!(!append(&path, entry("ours", HistoryStatus::Done)).unwrap());
    assert!(!clear(&path).unwrap());

    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert_eq!(file_names(dir.path()), ["history.json"]);
}

#[test]
fn two_writers_at_once_both_land() {
    let (_dir, path) = store();
    let writers = 8;
    let gate = Arc::new(Barrier::new(writers));
    let threads: Vec<_> = (0..writers)
        .map(|writer| {
            let (path, gate) = (path.clone(), Arc::clone(&gate));
            std::thread::spawn(move || {
                gate.wait();
                for run in 0..5 {
                    let id = format!("{writer}-{run}");
                    while append(&path, entry(&id, HistoryStatus::Done)).is_err() {
                        std::thread::yield_now();
                    }
                }
            })
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }

    let mut stored = ids(&path);
    stored.sort();
    stored.dedup();
    assert_eq!(stored.len(), writers * 5);
}

#[test]
fn clearing_empties_the_file_and_keeps_it_readable() {
    let (_dir, path) = store();
    append(&path, entry("first", HistoryStatus::Done)).unwrap();

    assert!(clear(&path).unwrap());

    assert!(load(&path).is_empty());
    assert!(append(&path, entry("next", HistoryStatus::Done)).unwrap());
    assert_eq!(ids(&path), ["next"]);
}

#[test]
fn a_list_that_cannot_be_read_names_its_file_and_the_reason() {
    let (_dir, path) = store();
    std::fs::create_dir(&path).unwrap();

    let error = clear(&path).unwrap_err();

    assert_eq!(error.kind, "app-file-failed");
    assert_eq!(error.fields["path"], path.display().to_string());
    assert_eq!(error.fields["detailTag"], "foreign");
}

#[test]
fn a_failure_is_stored_with_the_parts_its_translated_sentence_needs() {
    let error = AppError::from(iqleb_core::IqlebError::EmptyInput {
        path: "/data/orders.csv".into(),
        detail: iqleb_core::Detail::None,
    });
    let failed = run(&["/data/orders.csv"])
        .finished_one(&Err(error))
        .unwrap();
    let (_dir, path) = store();
    append(&path, failed).unwrap();

    let stored = serde_json::to_value(&load(&path)[0]).unwrap();

    assert_eq!(stored["error"]["kind"], "empty-input");
    assert_eq!(stored["error"]["fields"]["path"], "/data/orders.csv");
}

#[test]
fn a_stopped_run_is_stored_as_stopped_and_a_failure_keeps_its_kind_and_sentence() {
    let stopped = run(&["/data/orders.csv"])
        .finished_one(&Err(cancelled()))
        .unwrap();
    assert_eq!(stopped.status, HistoryStatus::Stopped);
    assert_eq!(
        (stopped.from.as_str(), stopped.to.as_str()),
        ("csv", "parquet")
    );
    assert!(stopped.outputs.is_empty());

    let failed = run(&["/data/orders.csv"])
        .finished_one(&Err(internal_error("the disk is full")))
        .unwrap();
    assert_eq!(failed.status, HistoryStatus::Failed);
    assert_eq!(
        failed.error,
        Some(HistoryError {
            kind: "internal".into(),
            message: "the disk is full".into(),
            fields: BTreeMap::from([("detail".into(), "the disk is full".into())]),
        })
    );
    assert_eq!(failed.options["codec"], "zstd:3");

    let (_dir, path) = store();
    append(&path, stopped).unwrap();
    assert_eq!(load(&path)[0].status, HistoryStatus::Stopped);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"status\": \"stopped\""), "{text}");
}

#[test]
fn a_folder_run_counts_its_files_and_caps_the_stored_paths() {
    let many: Vec<String> = (0..HISTORY_PATHS_CAP + 5)
        .map(|index| format!("/data/in/{index}.csv"))
        .collect();
    let refused = Run::start("gui-2", &many, "csv", [])
        .finished_many(&Err(internal_error("no")))
        .unwrap();
    assert_eq!(refused.input_count, HISTORY_PATHS_CAP + 5);
    assert_eq!(refused.inputs.len(), HISTORY_PATHS_CAP);

    let empty = Run::start("gui-3", &["/data/in".to_string()], "csv", [])
        .finished_many(&Ok(Vec::new()))
        .unwrap();
    assert_eq!(empty.status, HistoryStatus::Done);
    assert_eq!((empty.name.as_str(), empty.from.as_str()), ("in", ""));
    assert_eq!((empty.input_bytes, empty.output_bytes), (None, None));
}

#[test]
fn a_run_is_stored_under_the_name_it_is_given() {
    let stored = |path: Option<&str>| {
        let entry = run(&["/data/shoot/orders.csv", "/data/shoot/logo.png"])
            .named_after(path.map(str::to_owned))
            .finished_many(&Ok(Vec::new()))
            .unwrap();
        (entry.name, entry.from)
    };
    let from = "csv".to_string();

    assert_eq!(
        stored(Some("/data/shoot")),
        ("shoot".to_string(), from.clone())
    );
    assert_eq!(stored(Some("/")), ("/".to_string(), from.clone()));
    assert_eq!(stored(None), ("orders.csv".to_string(), from));
}

#[test]
fn a_convert_that_never_started_writes_nothing() {
    for kind in [
        AppErrorKind::ConversionRunning,
        AppErrorKind::OperationInProgress,
        AppErrorKind::InvalidOperation,
    ] {
        let refusal = AppError::new(kind, "refused", []);
        assert!(run(&["/data/orders.csv"])
            .finished_one(&Err(refusal.clone()))
            .is_none());
        assert!(run(&["/data/orders.csv"])
            .finished_many(&Err(refusal))
            .is_none());
    }
}

#[test]
fn history_inputs_are_kept_only_while_they_are_regular_files_and_outputs_become_known() {
    let dir = tempfile::tempdir().unwrap();
    let present = dir.path().join("orders.csv");
    let output = dir.path().join("orders.parquet");
    let folder = dir.path().join("folder.csv");
    std::fs::write(&present, b"a\n").unwrap();
    std::fs::write(&output, b"PAR1").unwrap();
    std::fs::create_dir(&folder).unwrap();
    let gone_input = dir.path().join("gone.csv");
    let gone_output = dir.path().join("gone.parquet");
    let text = |path: &Path| path.display().to_string();
    let stored = HistoryEntry {
        inputs: vec![text(&present), text(&gone_input), text(&folder)],
        outputs: vec![text(&output), text(&gone_output), text(&folder)],
        ..entry("seeded", HistoryStatus::Done)
    };
    let (inputs, outputs) = (KnownInputs::default(), KnownOutputs::default());

    let admitted = admit(vec![stored], &inputs, &outputs);

    assert_eq!(admitted[0].inputs, [text(&present)]);
    assert_eq!(admitted[0].name, "orders.csv");
    assert_eq!(admitted[0].outputs.len(), 3);
    assert_eq!(inputs.lookup(&text(&present)), InputLookup::Known);
    assert_eq!(inputs.lookup(&text(&gone_input)), InputLookup::Unknown);
    assert_eq!(outputs.lookup(&text(&output)), OutputLookup::Known);
    assert_eq!(outputs.lookup(&text(&gone_output)), OutputLookup::Missing);
    assert_eq!(outputs.lookup(&text(&folder)), OutputLookup::Unknown);
    assert_eq!(outputs.lookup(&text(&present)), OutputLookup::Unknown);
}

#[cfg(windows)]
#[test]
fn an_entry_waits_for_a_program_that_holds_the_file_and_keeps_the_rest() {
    use std::os::windows::fs::OpenOptionsExt;

    let (_dir, path) = store();
    append(&path, entry("first", HistoryStatus::Done)).unwrap();
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&path)
        .unwrap();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(50));
            drop(held);
        });
        append(&path, entry("second", HistoryStatus::Done)).unwrap();
    });

    assert_eq!(ids(&path), ["second", "first"]);
}

#[test]
fn a_newer_file_of_any_shape_is_left_as_it_is() {
    for theirs in [
        &b"{\"schemaVersion\":2,\"entries\":{\"v2\":true}}"[..],
        b"{\"schemaVersion\":2,\"runs\":[]}",
        b"{\"schemaVersion\":1.5,\"entries\":[]}",
        b"{\"schemaVersion\":\"2\",\"entries\":7}",
    ] {
        let (dir, path) = store();
        std::fs::write(&path, theirs).unwrap();

        assert!(load(&path).is_empty());
        assert!(!append(&path, entry("ours", HistoryStatus::Done)).unwrap());
        assert!(!clear(&path).unwrap());

        assert_eq!(std::fs::read(&path).unwrap(), theirs);
        assert_eq!(file_names(dir.path()), ["history.json"]);
    }
}

#[test]
fn a_file_with_too_many_entries_or_paths_is_read_only_up_to_the_caps() {
    let (_dir, path) = store();
    let wide = HistoryEntry {
        inputs: vec!["/data/in.csv".into(); HISTORY_PATHS_CAP + 3],
        outputs: vec!["/data/out.csv".into(); HISTORY_PATHS_CAP + 3],
        ..entry("wide", HistoryStatus::Done)
    };
    let file = serde_json::json!({
        "schemaVersion": 1,
        "entries": vec![wide; HISTORY_CAP + 3],
    });
    std::fs::write(&path, serde_json::to_vec(&file).unwrap()).unwrap();

    let loaded = load(&path);

    assert_eq!(loaded.len(), HISTORY_CAP);
    assert_eq!(loaded[0].inputs.len(), HISTORY_PATHS_CAP);
    assert_eq!(loaded[0].outputs.len(), HISTORY_PATHS_CAP);
}

#[test]
fn the_source_format_is_stored_under_its_frontend_key() {
    let from = |input: &str| {
        Run::start("gui-4", &[input.to_string()], "csv", [])
            .finished_one(&Err(cancelled()))
            .unwrap()
            .from
    };
    assert_eq!(from("/data/clip.3gp"), "threegp");
    assert_eq!(from("/data/site.tgz"), "targz");
    assert_eq!(from("/data/notes.txt"), "txt");
    assert_eq!(from("/data/unknown.zzz"), "");
}

#[test]
fn a_stopped_folder_run_counts_the_files_that_failed_before_it_stopped() {
    let stopped = queue(vec![
        failed(internal_error("the disk is full")),
        failed(cancelled()),
    ]);
    assert_eq!(stopped.status, HistoryStatus::Stopped);
    assert_eq!(stopped.failed_count, 1);

    let text = serde_json::to_string(&stopped).unwrap();
    assert!(text.contains("\"failedCount\":1"), "{text}");
    let older = text.replace("\"failedCount\":1,", "");
    assert_eq!(
        serde_json::from_str::<HistoryEntry>(&older)
            .unwrap()
            .failed_count,
        0
    );
}

const IMAGE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/icons/32x32.png");

fn converted(dir: &Path, input: &str, output: &str, to: OutputFormat) -> BatchFileOutcome {
    let source = dir.join(input);
    if input.ends_with(".png") {
        std::fs::copy(IMAGE, &source).unwrap();
    } else {
        std::fs::write(&source, "id,city\n1,Homs\n").unwrap();
    }
    let options = iqleb_core::ConvertOptions {
        to,
        ..Default::default()
    };
    let row = crate::commands::batch::batch_outcome(
        0,
        input.to_owned(),
        &source,
        &dir.join(output),
        &options,
    );
    assert!(row.ok, "{:?}", row.error);
    row
}

fn failed(error: AppError) -> BatchFileOutcome {
    BatchFileOutcome::failed(0, "/data/in/a.csv".into(), Vec::new(), error)
}

fn kept(path: &str) -> AppError {
    let mut error = internal_error("the check found a difference");
    error
        .fields
        .insert(PUBLISHED_FIELD.to_owned(), path.to_owned());
    error
}

fn queue(outcomes: Vec<BatchFileOutcome>) -> HistoryEntry {
    Run::start("gui-6", &["/data/in".to_string()], "csv", [])
        .finished_many(&Ok(outcomes))
        .unwrap()
}

#[test]
fn a_queue_carries_a_check_level_only_when_every_finished_file_passed_the_same_one() {
    let dir = tempfile::tempdir().unwrap();
    let counted = converted(
        dir.path(),
        "orders.csv",
        "orders.parquet",
        OutputFormat::Parquet,
    );
    let exact = converted(dir.path(), "logo.png", "logo.bmp", OutputFormat::Bmp);
    let unchecked = converted(dir.path(), "logo.png", "logo.pdf", OutputFormat::Pdf);
    let level = |outcomes| queue(outcomes).verification;

    assert_eq!(
        level(vec![
            counted.clone(),
            failed(internal_error("no")),
            counted.clone()
        ]),
        Some(CheckLevel::Counts)
    );
    assert_eq!(level(vec![counted.clone(), exact]), None);
    assert_eq!(level(vec![counted.clone(), unchecked.clone()]), None);
    assert_eq!(level(vec![unchecked, counted]), None);
    assert_eq!(level(vec![failed(internal_error("no"))]), None);
}

#[test]
fn a_file_kept_after_a_failed_check_is_listed_in_the_outputs() {
    let single = run(&["/data/orders.csv"])
        .finished_one(&Err(kept("/data/orders.tsv")))
        .unwrap();
    assert_eq!(single.status, HistoryStatus::Failed);
    assert_eq!(single.outputs, ["/data/orders.tsv"]);

    let dir = tempfile::tempdir().unwrap();
    let done = converted(
        dir.path(),
        "orders.csv",
        "orders.parquet",
        OutputFormat::Parquet,
    );
    let written = done.output_path.clone().unwrap();
    let mixed = queue(vec![
        done,
        failed(kept("/data/b.tsv")),
        failed(internal_error("no")),
    ]);
    assert_eq!(mixed.outputs, [written, "/data/b.tsv".to_string()]);
    assert_eq!(mixed.failed_count, 2);

    let many = (0..HISTORY_PATHS_CAP + 5)
        .map(|index| failed(kept(&format!("/data/{index}.tsv"))))
        .collect();
    assert_eq!(queue(many).outputs.len(), HISTORY_PATHS_CAP);
}

#[test]
fn an_entry_written_before_the_check_level_existed_is_read_without_one() {
    let (_dir, path) = store();
    let checked = HistoryEntry {
        verification: Some(CheckLevel::Counts),
        ..entry("checked", HistoryStatus::Done)
    };
    append(&path, checked).unwrap();
    assert_eq!(load(&path)[0].verification, Some(CheckLevel::Counts));

    let mut file: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(file["entries"][0]["verification"], "counts");
    file["entries"][0]
        .as_object_mut()
        .unwrap()
        .remove("verification");
    std::fs::write(&path, serde_json::to_vec(&file).unwrap()).unwrap();

    let older = load(&path);
    assert_eq!(older[0].id, "checked");
    assert_eq!(older[0].verification, None);
}

#[test]
fn only_a_parquet_run_stores_its_codec() {
    assert_eq!(
        codec_option(OutputFormat::Parquet, "zstd:3"),
        Some(("codec", "zstd:3".to_string()))
    );
    assert_eq!(codec_option(OutputFormat::Csv, "zstd:3"), None);
}

fn stored(path: &Path, names: &[&str]) {
    for name in names.iter().rev() {
        append(path, entry(name, HistoryStatus::Done)).unwrap();
    }
}

fn named(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

#[test]
fn removing_drops_only_the_named_entries_and_keeps_the_order_of_the_rest() {
    let (dir, path) = store();
    stored(&path, &["e", "d", "c", "b", "a"]);

    assert!(remove(&path, &named(&["d", "b"])).unwrap());

    assert_eq!(ids(&path), ["e", "c", "a"]);
    assert_eq!(file_names(dir.path()), ["history.json"]);
}

#[test]
fn removing_ids_that_are_not_stored_changes_nothing() {
    let (_dir, path) = store();
    stored(&path, &["b", "a"]);
    let bytes = std::fs::read(&path).unwrap();

    assert!(remove(&path, &named(&["z"])).unwrap());
    assert!(remove(&path, &[]).unwrap());

    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}

#[test]
fn removing_from_a_newer_file_answers_false_and_leaves_it_as_it_is() {
    let (dir, path) = store();
    let file = serde_json::json!({
        "schemaVersion": 2,
        "entries": [entry("theirs", HistoryStatus::Done)],
        "later": true,
    });
    let bytes = serde_json::to_vec(&file).unwrap();
    std::fs::write(&path, &bytes).unwrap();

    assert!(!remove(&path, &named(&["theirs"])).unwrap());

    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert_eq!(file_names(dir.path()), ["history.json"]);
}

#[test]
fn a_removal_announces_the_change_exactly_once() {
    let (_dir, path) = store();
    stored(&path, &["b", "a"]);
    let mut announced = 0;

    assert!(remove_and_notify(&path, &named(&["a"]), || announced += 1).unwrap());

    assert_eq!(announced, 1);
    assert_eq!(ids(&path), ["b"]);
}

#[test]
fn removing_an_entry_leaves_its_source_and_every_result_on_disk() {
    let (dir, path) = store();
    let source = dir.path().join("orders.csv");
    let results = [
        dir.path().join("orders.parquet"),
        dir.path().join("orders-2.parquet"),
    ];
    std::fs::write(&source, b"id\n1\n").unwrap();
    for result in &results {
        std::fs::write(result, b"data").unwrap();
    }
    let kept = HistoryEntry {
        inputs: vec![source.display().to_string()],
        outputs: results
            .iter()
            .map(|result| result.display().to_string())
            .collect(),
        output_count: 2,
        ..entry("run", HistoryStatus::Done)
    };
    append(&path, kept).unwrap();

    assert!(remove(&path, &named(&["run"])).unwrap());

    assert!(ids(&path).is_empty());
    assert_eq!(std::fs::read(&source).unwrap(), b"id\n1\n");
    for result in &results {
        assert_eq!(std::fs::read(result).unwrap(), b"data");
    }
}

#[test]
fn removing_from_a_history_that_was_never_written_creates_no_file() {
    let (dir, path) = store();

    assert!(remove(&path, &named(&["a"])).unwrap());

    assert!(file_names(dir.path()).is_empty());
}

#[test]
fn removing_from_a_damaged_file_moves_it_aside_as_loading_does() {
    let (dir, path) = store();
    std::fs::write(&path, b"[]").unwrap();

    assert!(remove(&path, &named(&["a"])).unwrap());

    let kept = file_names(dir.path());
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_ne!(kept[0], "history.json");
    assert_eq!(std::fs::read(dir.path().join(&kept[0])).unwrap(), b"[]");
}

#[test]
fn try_load_returns_empty_for_missing_or_empty_file() {
    let (_dir, path) = store();
    assert!(try_load(&path).unwrap().is_empty());
    std::fs::write(&path, b"").unwrap();
    assert!(try_load(&path).unwrap().is_empty());
}

#[test]
fn try_load_surfaces_unreadable_and_locked_errors() {
    let (_dir, path) = store();
    std::fs::create_dir(&path).unwrap();
    let unreadable = try_load(&path).unwrap_err();
    assert_eq!(unreadable.kind, "app-file-failed");
    assert_eq!(unreadable.fields["path"], path.display().to_string());

    let (_lock_dir, lock_path) = store();
    let _held = lock_config_file(&lock_path).unwrap();
    let locked = try_load(&lock_path).unwrap_err();
    assert_eq!(locked.kind, "app-file-locked");
    assert_eq!(locked.fields["file"], "history.json");
}

#[test]
fn try_load_moves_corrupt_or_oversized_file_aside_and_returns_app_file_failed() {
    for damaged in [
        &b"{\"schemaVersion\": 1, \"entries\": [{\"id\""[..],
        b"[]",
        b"{\"entries\": []}",
        b"{\"schemaVersion\": 1, \"entries\": 7}",
    ] {
        let (dir, path) = store();
        std::fs::write(&path, damaged).unwrap();

        let error = try_load(&path).unwrap_err();

        assert_eq!(error.kind, "app-file-failed");
        assert_eq!(error.fields["path"], path.display().to_string());
        assert!(!path.exists());
        let kept = file_names(dir.path());
        assert_eq!(kept.len(), 1, "{kept:?}");
        assert_ne!(kept[0], "history.json");
        assert_eq!(std::fs::read(dir.path().join(&kept[0])).unwrap(), damaged);
        append(&path, entry("after", HistoryStatus::Done)).unwrap();
        assert_eq!(ids(&path), ["after"]);
    }

    let (dir, path) = store();
    std::fs::File::create(&path)
        .unwrap()
        .set_len(HISTORY_BYTES_CAP + 1)
        .unwrap();

    let error = try_load(&path).unwrap_err();

    assert_eq!(error.kind, "app-file-failed");
    assert_eq!(error.fields["path"], path.display().to_string());
    assert!(!path.exists());
    let kept = file_names(dir.path());
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_ne!(kept[0], "history.json");
    assert!(append(&path, entry("after", HistoryStatus::Done)).unwrap());
    assert_eq!(ids(&path), ["after"]);
}

#[test]
fn try_load_reads_real_history_copy_shape_and_surfaces_corrupted_variant() {
    let real_json = serde_json::json!({
        "schemaVersion": 1,
        "entries": [
            {
                "id": "gui-1798477444874-1",
                "name": "AL_Nationalitaet_RGS_Bundesland.parquet",
                "inputs": ["C:\\Users\\example\\Downloads\\AL_Nationalitaet_RGS_Bundesland.parquet"],
                "inputCount": 1,
                "outputs": ["C:\\Users\\example\\Downloads\\AL_Nationalitaet_RGS_Bundesland.txt"],
                "outputCount": 1,
                "failedCount": 0,
                "from": "parquet",
                "to": "delimited-text",
                "status": "done",
                "startedAt": 1798477444878_u64,
                "finishedAt": 1798477444929_u64,
                "durationMs": 51,
                "inputBytes": 204168,
                "outputBytes": 2603762,
                "error": null,
                "options": {},
                "verification": "counts"
            }
        ]
    });
    let (dir, path) = store();
    let bytes = serde_json::to_vec_pretty(&real_json).unwrap();
    std::fs::write(&path, &bytes).unwrap();

    let entries = try_load(&path).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].id, "gui-1798477444874-1");
    assert_eq!(entries[0].from, "parquet");
    assert_eq!(entries[0].to, "delimited-text");
    assert_eq!(entries[0].verification, Some(CheckLevel::Counts));

    std::fs::write(&path, &bytes[..bytes.len() / 2]).unwrap();
    let error = try_load(&path).unwrap_err();
    assert_eq!(error.kind, "app-file-failed");
    assert!(!path.exists());
    let kept = file_names(dir.path());
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_ne!(kept[0], "history.json");
}
