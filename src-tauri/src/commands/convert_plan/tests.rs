use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use iqleb_core::ConversionCancellation;
use serde_json::Value;

use crate::inputs::saving::SavingArgs;
use crate::known_folders::KnownFolders;
use crate::test_support::{file_names, non_unicode_name};

use super::*;

const IMAGE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/icons/32x32.png");

fn template() -> PlanTemplate {
    PlanTemplate {
        codec: "snappy".into(),
        row_group_size: 122_880,
        jobs: 1,
        ..PlanTemplate::default()
    }
}

fn csv(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, "id,name\n1,Ada\n").unwrap();
    path
}

fn item(input: &Path, to: &str) -> PlanItem {
    PlanItem {
        input: input.display().to_string(),
        to: to.into(),
    }
}

fn run(items: &[PlanItem], saving: &Saving, cancel_after: Option<usize>) -> Vec<Value> {
    run_mirrored(items, saving, None, &KnownOutputs::default(), cancel_after)
}

fn run_mirrored(
    items: &[PlanItem],
    saving: &Saving,
    root: Option<&Path>,
    known: &KnownOutputs,
    cancel_after: Option<usize>,
) -> Vec<Value> {
    let mirror = root.map(|root| MirrorArgs {
        root: root.display().to_string(),
    });
    let cancellation = ConversionCancellation::new();
    let finished = AtomicUsize::new(0);
    let emitted = std::sync::Mutex::new(Vec::new());
    let sink = BatchSink {
        known,
        cancellation: &cancellation,
        emit: &|outcome| {
            emitted
                .lock()
                .unwrap()
                .push(serde_json::to_value(outcome).unwrap()["index"].clone());
            if Some(finished.fetch_add(1, Ordering::SeqCst) + 1) == cancel_after {
                cancellation.cancel();
            }
        },
    };
    let outcomes: Vec<Value> = template()
        .convert(items, saving, mirror.as_ref(), &sink, &|_| {})
        .expect("plan runs")
        .iter()
        .map(|outcome| serde_json::to_value(outcome).unwrap())
        .collect();
    let indexes: Vec<Value> = (0..items.len()).map(Value::from).collect();
    assert_eq!(*emitted.lock().unwrap(), indexes);
    outcomes
}

#[test]
fn each_file_is_written_beside_its_original_in_its_own_target_in_item_order() {
    let dir = tempfile::tempdir().unwrap();
    let table = csv(dir.path(), "a.csv");
    let picture = dir.path().join("b.png");
    std::fs::copy(IMAGE, &picture).unwrap();

    let outcomes = run(
        &[item(&table, "parquet"), item(&picture, "webp")],
        &Saving::default(),
        None,
    );

    assert_eq!(outcomes.len(), 2);
    assert_eq!(outcomes[0]["index"], 0);
    assert_eq!(outcomes[0]["ok"], true, "{}", outcomes[0]);
    assert_eq!(
        outcomes[0]["outputPath"],
        dir.path().join("a.parquet").display().to_string()
    );
    assert_eq!(outcomes[1]["index"], 1);
    assert_eq!(outcomes[1]["ok"], true, "{}", outcomes[1]);
    assert_eq!(
        outcomes[1]["outputPath"],
        dir.path().join("b.webp").display().to_string()
    );
    assert_eq!(
        file_names(dir.path()),
        ["a.csv", "a.parquet", "b.png", "b.webp"]
    );
}

#[test]
fn a_plan_with_replace_converts_beside_a_skipped_file_and_leaves_it_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let table = csv(dir.path(), "data.csv");
    let skipped = dir.path().join("data.json");
    std::fs::write(&skipped, "made by hand").unwrap();
    let args: SavingArgs =
        serde_json::from_value(serde_json::json!({ "onExisting": "replace", "keep": [skipped] }))
            .unwrap();

    let outcomes = run(
        &[item(&table, "json")],
        &args.checked(&KnownFolders::default()).unwrap(),
        None,
    );

    assert_eq!(outcomes[0]["ok"], true, "{}", outcomes[0]);
    assert_eq!(
        outcomes[0]["outputPath"],
        dir.path().join("data (1).json").display().to_string()
    );
    assert_eq!(std::fs::read_to_string(&skipped).unwrap(), "made by hand");
}

#[test]
fn a_target_the_engine_does_not_list_for_the_format_fails_that_file_alone() {
    let dir = tempfile::tempdir().unwrap();
    let first = csv(dir.path(), "a.csv");
    let second = csv(dir.path(), "b.csv");

    let outcomes = run(
        &[item(&first, "webp"), item(&second, "json")],
        &Saving::default(),
        None,
    );

    assert_eq!(outcomes[0]["ok"], false);
    assert_eq!(outcomes[0]["error"]["kind"], "unsupported-conversion");
    assert_eq!(outcomes[1]["ok"], true, "{}", outcomes[1]);
    assert_eq!(file_names(dir.path()), ["a.csv", "b.csv", "b.json"]);
}

#[test]
fn a_folder_among_the_items_is_refused_for_that_item_alone() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Reports");
    std::fs::create_dir(&folder).unwrap();
    let table = csv(dir.path(), "a.csv");

    let outcomes = run(
        &[item(&folder, "json"), item(&table, "json")],
        &Saving::default(),
        None,
    );

    assert_eq!(outcomes[0]["error"]["kind"], "input-is-folder");
    assert_eq!(outcomes[1]["ok"], true, "{}", outcomes[1]);
}

#[test]
fn cancelling_after_the_first_file_keeps_it_and_cancels_every_file_not_started() {
    let dir = tempfile::tempdir().unwrap();
    let items: Vec<PlanItem> = ["a", "b", "c"]
        .iter()
        .map(|name| item(&csv(dir.path(), &format!("{name}.csv")), "json"))
        .collect();

    let outcomes = run(&items, &Saving::default(), Some(1));

    assert_eq!(outcomes[0]["ok"], true, "{}", outcomes[0]);
    for outcome in &outcomes[1..] {
        assert_eq!(outcome["error"]["kind"], "cancelled", "{outcome}");
        assert_eq!(outcome["error"]["fields"]["stage"], "queue", "{outcome}");
    }
    assert_eq!(
        file_names(dir.path()),
        ["a.csv", "a.json", "b.csv", "c.csv"]
    );
}

#[test]
fn opposite_conversions_in_one_folder_never_overwrite_an_input_or_each_other() {
    let dir = tempfile::tempdir().unwrap();
    let table = csv(dir.path(), "a.csv");
    let records = dir.path().join("a.json");
    std::fs::write(&records, r#"[{"id":2,"name":"Bo"}]"#).unwrap();

    let outcomes = run(
        &[item(&table, "json"), item(&records, "csv")],
        &Saving::default(),
        None,
    );

    assert!(outcomes.iter().all(|outcome| outcome["ok"] == true));
    assert_eq!(
        file_names(dir.path()),
        ["a (1).csv", "a (1).json", "a.csv", "a.json"]
    );
    assert_eq!(std::fs::read_to_string(&table).unwrap(), "id,name\n1,Ada\n");
    assert_eq!(
        std::fs::read_to_string(&records).unwrap(),
        r#"[{"id":2,"name":"Bo"}]"#
    );
    assert_eq!(
        outcomes[0]["outputPath"],
        dir.path().join("a (1).json").display().to_string()
    );
}

#[test]
fn every_result_lands_in_a_chosen_folder_and_an_unknown_folder_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let table = csv(dir.path(), "a.csv");
    let other = csv(dir.path(), "b.csv");
    let args = || -> SavingArgs {
        serde_json::from_value(serde_json::json!({ "folder": out.path().display().to_string() }))
            .unwrap()
    };

    let refused = args().checked(&KnownFolders::default()).unwrap_err();
    assert_eq!(refused.kind, "forbidden");

    let known = KnownFolders::default();
    known.record(out.path());
    let saving = args().checked(&known).unwrap();
    let outcomes = run(
        &[item(&table, "json"), item(&other, "parquet")],
        &saving,
        None,
    );

    assert!(outcomes.iter().all(|outcome| outcome["ok"] == true));
    assert_eq!(file_names(out.path()), ["a.json", "b.parquet"]);
    assert_eq!(file_names(dir.path()), ["a.csv", "b.csv"]);
}

#[test]
fn more_items_than_the_cap_are_refused_before_anything_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let items: Vec<PlanItem> = (0..=crate::inputs::MAX_FANOUT_FILES)
        .map(|i| item(&dir.path().join(format!("f{i}.csv")), "json"))
        .collect();
    let known = KnownOutputs::default();
    let cancellation = ConversionCancellation::new();
    let sink = BatchSink {
        known: &known,
        cancellation: &cancellation,
        emit: &|_| {},
    };
    let error = template()
        .convert(&items, &Saving::default(), None, &sink, &|_| {})
        .unwrap_err();
    assert_eq!(error.kind, "fanout-truncated");
    assert!(file_names(dir.path()).is_empty());
}

#[test]
fn a_mixed_run_is_recorded_as_mixed_with_every_input() {
    let items = [
        item(Path::new("/d/a.csv"), "parquet"),
        item(Path::new("/d/b.png"), "WEBP"),
    ];
    let entry = plan_run("op", &items, "zstd")
        .finished_many(&Ok(Vec::new()))
        .unwrap();
    assert_eq!(entry.to, "mixed");
    assert_eq!(entry.inputs, ["/d/a.csv", "/d/b.png"]);
    assert_eq!(entry.options.get("codec").map(String::as_str), Some("zstd"));
}

#[test]
fn a_run_with_one_target_is_recorded_with_that_target() {
    let items = [
        item(Path::new("/d/a.csv"), "json"),
        item(Path::new("/d/b.csv"), "JSON"),
    ];
    let entry = plan_run("op", &items, "snappy")
        .finished_many(&Ok(Vec::new()))
        .unwrap();
    assert_eq!(entry.to, "json");
    assert_eq!(entry.inputs, ["/d/a.csv", "/d/b.csv"]);
    assert!(entry.options.is_empty());
}

#[test]
fn one_options_template_serves_targets_its_groups_do_not_apply_to() {
    let template = PlanTemplate {
        extras: serde_json::from_value(serde_json::json!({
            "verification": "values",
            "archiveLevel": 19
        }))
        .unwrap(),
        image: serde_json::from_value(serde_json::json!({ "quality": 70 })).unwrap(),
        codec: "zstd".into(),
        ..template()
    };

    let parquet = template.options_for(OutputFormat::Parquet).unwrap();
    assert!(parquet.verify_values);
    assert_eq!(parquet.archive_level, None);

    assert!(
        template
            .options_for(OutputFormat::Arrow)
            .unwrap()
            .verify_values
    );

    let json = template.options_for(OutputFormat::Json).unwrap();
    assert!(!json.verify_values);
    assert_eq!(json.archive_level, None);

    let webp = template.options_for(OutputFormat::Webp).unwrap();
    assert!(!webp.verify_values);
    assert_eq!(webp.image.quality(), 70);

    let zstd = template.options_for(OutputFormat::Zst).unwrap();
    assert_eq!(zstd.archive_level, Some(19));
}

#[test]
fn an_option_out_of_range_for_one_target_leaves_the_other_targets_usable() {
    let template = PlanTemplate {
        extras: serde_json::from_value(serde_json::json!({ "archiveLevel": 99 })).unwrap(),
        ..template()
    };
    assert!(template.options_for(OutputFormat::Zst).is_err());
    assert!(template.options_for(OutputFormat::Json).is_ok());
}

fn saving_in(folder: &Path) -> Saving {
    let known = KnownFolders::default();
    known.record(folder);
    serde_json::from_value::<SavingArgs>(
        serde_json::json!({ "folder": folder.display().to_string() }),
    )
    .unwrap()
    .checked(&known)
    .unwrap()
}

fn keep_subfolders(keep: bool) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source");
    let out = dir.path().join("output");
    std::fs::create_dir_all(source.join("2025")).unwrap();
    std::fs::create_dir(&out).unwrap();
    let receipt = csv(&source.join("2025"), "receipt.csv");
    let known = KnownOutputs::default();
    let outcomes = run_mirrored(
        &[item(&receipt, "parquet")],
        &saving_in(&out),
        keep.then_some(source.as_path()),
        &known,
        None,
    );
    assert_eq!(outcomes[0]["ok"], true, "{}", outcomes[0]);
    assert!(matches!(
        known.lookup(&out.display().to_string()),
        crate::known_outputs::OutputLookup::Known
    ));
    let written = PathBuf::from(outcomes[0]["outputPath"].as_str().unwrap());
    written
        .strip_prefix(&out)
        .unwrap()
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect()
}

#[test]
fn keep_subfolders_writes_a_result_in_the_same_subfolder_of_the_chosen_folder() {
    assert_eq!(keep_subfolders(true), ["2025", "receipt.parquet"]);
}

#[test]
fn without_keep_subfolders_every_result_lands_flat_in_the_chosen_folder() {
    assert_eq!(keep_subfolders(false), ["receipt.parquet"]);
}

#[test]
fn keep_subfolders_is_ignored_when_results_are_saved_next_to_the_originals() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source");
    std::fs::create_dir_all(source.join("2025")).unwrap();
    let receipt = csv(&source.join("2025"), "receipt.csv");
    let outcomes = run_mirrored(
        &[item(&receipt, "json")],
        &Saving::default(),
        Some(&source),
        &KnownOutputs::default(),
        None,
    );
    assert_eq!(
        file_names(&source.join("2025")),
        ["receipt.csv", "receipt.json"]
    );
    assert_eq!(outcomes[0]["ok"], true, "{}", outcomes[0]);
}

#[test]
fn a_file_already_in_a_chosen_folder_inside_the_tree_gets_a_skipped_outcome() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source");
    let out = source.join("converted");
    std::fs::create_dir_all(&out).unwrap();
    let table = csv(&source, "a.csv");
    let old = csv(&out, "old.csv");

    let outcomes = run_mirrored(
        &[item(&table, "json"), item(&old, "json")],
        &saving_in(&out),
        Some(&source),
        &KnownOutputs::default(),
        None,
    );

    assert_eq!(outcomes.len(), 2);
    assert_eq!(outcomes[0]["ok"], true);
    assert_eq!(outcomes[1]["input"], old.display().to_string());
    assert_eq!(outcomes[1]["skipped"], true);
    assert_eq!(outcomes[1]["error"]["kind"], "inside-output-folder");
    assert_eq!(file_names(&out), ["a.json", "old.csv"]);
}

#[cfg_attr(
    not(any(windows, target_os = "linux")),
    ignore = "macOS file systems refuse a file name that is not valid Unicode"
)]
#[test]
fn a_non_unicode_name_walked_in_a_folder_is_planned_lossily_and_fails_alone() {
    let dir = tempfile::tempdir().unwrap();
    csv(dir.path(), "good.csv");
    let odd = dir.path().join(non_unicode_name("caf", ".csv"));
    std::fs::write(&odd, "id,name\n1,Ada\n").unwrap();

    let plan =
        crate::commands::plan_folder::folder_plan(&[dir.path().to_string_lossy().into_owned()]);
    let mut files: Vec<Value> = plan
        .files
        .iter()
        .map(|file| serde_json::to_value(file).unwrap())
        .collect();
    files.sort_by_key(|file| file["rel"].to_string());
    let lossy = dir.path().join("caf\u{FFFD}.csv");
    assert_eq!(files.len(), 2);
    assert_eq!(files[0]["rel"], "caf\u{FFFD}.csv");
    assert_eq!(files[0]["path"], lossy.display().to_string());
    assert_eq!(files[0]["format"], "csv");
    assert_eq!(files[1]["rel"], "good.csv");

    let items: Vec<PlanItem> = files
        .iter()
        .map(|file| item(Path::new(file["path"].as_str().unwrap()), "json"))
        .collect();
    let outcomes = run(&items, &Saving::default(), None);

    assert_eq!(outcomes[0]["ok"], false, "{}", outcomes[0]);
    assert_eq!(outcomes[0]["error"]["kind"], "io");
    assert_eq!(outcomes[1]["ok"], true, "{}", outcomes[1]);
    assert!(odd.exists());
    assert!(!dir.path().join("caf\u{FFFD}.json").exists());
}
