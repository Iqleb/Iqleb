use std::path::{Path, PathBuf};

use iqleb_core::{ConversionCancellation, OutputFormat};

use super::*;
use crate::test_support::{cancelling_after, file_names};

const PAIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../core/tests/fixtures/fonts/cjk-pair.ttc"
);
const MIXED: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../core/tests/fixtures/fonts/mixed.ttc"
);
const SINGLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../core/tests/fixtures/fonts/latin.ttf"
);

fn copy_font(dir: &Path, source: &str, name: &str) -> PathBuf {
    let font = dir.join(name);
    std::fs::copy(source, &font).expect("copy font");
    font
}

fn run(
    dir: &Path,
    source: &str,
    cancel_after: Option<usize>,
    keep_partial: bool,
) -> (Vec<serde_json::Value>, Vec<String>) {
    let font = copy_font(dir, source, "family.ttc");
    let cancellation = ConversionCancellation::new();
    let planned = plan_members(&font, OutputFormat::Ttf, &cancellation, &Default::default())
        .expect("plan members");
    let template = ConvertOptions {
        to: OutputFormat::Ttf,
        ..ConvertOptions::default()
    };
    let outcomes = cancelling_after(cancel_after, &cancellation, |sink| {
        convert_planned(&font, &planned, 1, &template, sink, keep_partial)
    });
    drop(planned);
    (outcomes, file_names(dir))
}

#[test]
fn every_member_gets_its_own_zero_padded_output_beside_the_collection() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (outcomes, files) = run(dir.path(), PAIR, None, false);
    assert_eq!(outcomes.len(), 2);
    assert!(
        outcomes.iter().all(|outcome| outcome["ok"] == true),
        "{outcomes:?}"
    );
    assert_eq!(files, ["family-001.ttf", "family-002.ttf", "family.ttc"]);
    for (index, outcome) in outcomes.iter().enumerate() {
        assert_eq!(outcome["input"], format!("{:03}", index + 1));
    }
}

#[test]
fn an_existing_member_font_is_never_overwritten_or_removed() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(dir.path().join("family-001.ttf"), b"mine").expect("write existing");
    let (outcomes, files) = run(dir.path(), PAIR, None, false);
    assert_eq!(
        std::fs::read(dir.path().join("family-001.ttf")).expect("read existing"),
        b"mine"
    );
    assert_eq!(files.len(), 4, "{files:?}");
    assert!(
        outcomes.iter().all(|outcome| outcome["ok"] == true),
        "{outcomes:?}"
    );
}

#[test]
fn a_member_that_fails_removes_the_members_already_written_but_never_an_existing_file() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(dir.path().join("family-001.ttf"), b"mine").expect("write existing");
    let (outcomes, files) = run(dir.path(), MIXED, None, false);
    assert_eq!(files, ["family-001.ttf", "family.ttc"]);
    assert_eq!(outcomes.len(), 3);
    for outcome in &outcomes[..2] {
        assert_eq!(outcome["error"]["kind"], "member-rolled-back", "{outcome}");
        assert!(outcome.get("outputPath").is_none(), "{outcome}");
    }
    assert_eq!(
        outcomes[2]["error"]["kind"], "font-refused",
        "{}",
        outcomes[2]
    );
}

#[test]
fn keeping_partial_output_keeps_the_members_written_before_a_failure() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (outcomes, files) = run(dir.path(), MIXED, None, true);
    assert_eq!(files, ["family-001.ttf", "family-002.ttf", "family.ttc"]);
    assert_eq!(outcomes[0]["ok"], true, "{}", outcomes[0]);
    assert_eq!(outcomes[1]["ok"], true, "{}", outcomes[1]);
    assert_eq!(outcomes[2]["ok"], false, "{}", outcomes[2]);
}

#[test]
fn cancelling_between_members_removes_the_members_already_written() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (outcomes, files) = run(dir.path(), PAIR, Some(1), false);
    assert_eq!(files, ["family.ttc"]);
    assert_eq!(outcomes.len(), 2);
    assert_eq!(outcomes[0]["error"]["kind"], "cancelled");
    assert_eq!(outcomes[1]["error"]["kind"], "cancelled");
}

#[test]
fn keeping_partial_output_keeps_the_members_written_before_a_cancel() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (outcomes, files) = run(dir.path(), PAIR, Some(1), true);
    assert_eq!(files, ["family-001.ttf", "family.ttc"]);
    assert_eq!(outcomes[0]["ok"], true);
    assert_eq!(outcomes[1]["error"]["kind"], "cancelled");
}

#[test]
fn a_run_cancelled_before_it_starts_writes_nothing() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (outcomes, files) = run(dir.path(), PAIR, Some(0), false);
    assert_eq!(files, ["family.ttc"]);
    for outcome in &outcomes {
        assert_eq!(outcome["error"]["kind"], "cancelled", "{outcome}");
    }
}

fn refusal(font: &Path, to: OutputFormat) -> AppError {
    plan_members(
        font,
        to,
        &ConversionCancellation::new(),
        &Default::default(),
    )
    .map(|planned| planned.len())
    .expect_err("refused")
}

#[test]
fn a_target_that_is_not_a_font_is_refused_before_any_reservation() {
    let dir = tempfile::tempdir().expect("temp dir");
    let font = copy_font(dir.path(), PAIR, "family.ttc");
    for target in [OutputFormat::Csv, OutputFormat::Png] {
        let error = refusal(&font, target);
        assert_eq!(error.kind, "unsupported-conversion");
    }
    assert_eq!(file_names(dir.path()), ["family.ttc"]);
}

#[test]
fn a_file_that_is_not_a_collection_is_refused_before_any_reservation() {
    let dir = tempfile::tempdir().expect("temp dir");
    let font = copy_font(dir.path(), SINGLE, "plain.ttf");
    let error = refusal(&font, OutputFormat::Woff2);
    assert_eq!(error.kind, "unsupported-conversion");
    assert_eq!(file_names(dir.path()), ["plain.ttf"]);
}

#[test]
fn a_damaged_collection_is_refused_before_any_reservation() {
    let dir = tempfile::tempdir().expect("temp dir");
    let font = dir.path().join("broken.ttc");
    std::fs::write(&font, b"ttcf\x00\x01\x00\x00\x00\x00\x00\x00").expect("write");
    refusal(&font, OutputFormat::Ttf);
    assert_eq!(file_names(dir.path()), ["broken.ttc"]);
}

#[test]
fn a_folder_is_refused_before_any_reservation() {
    let dir = tempfile::tempdir().expect("temp dir");
    let folder = dir.path().join("fonts.ttc");
    std::fs::create_dir(&folder).expect("create folder");
    let error = refusal(&folder, OutputFormat::Ttf);
    assert_eq!(error.kind, "input-is-folder");
}

#[test]
fn planning_a_cancelled_run_reserves_nothing() {
    let dir = tempfile::tempdir().expect("temp dir");
    let font = copy_font(dir.path(), PAIR, "family.ttc");
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    let error = plan_members(&font, OutputFormat::Ttf, &cancellation, &Default::default())
        .map(|planned| planned.len())
        .expect_err("cancelled");
    assert_eq!(error.kind, "cancelled");
    assert_eq!(file_names(dir.path()), ["family.ttc"]);
}

#[test]
fn an_opentype_collection_plans_one_otf_output_per_member() {
    let dir = tempfile::tempdir().expect("temp dir");
    let font = copy_font(
        dir.path(),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../core/tests/fixtures/fonts/cff-pair.otc"
        ),
        "family.otc",
    );
    let planned = plan_members(
        &font,
        OutputFormat::Otf,
        &ConversionCancellation::new(),
        &Default::default(),
    )
    .expect("plan members");
    let names: Vec<String> = planned
        .iter()
        .map(|(_, _, output)| {
            output
                .as_ref()
                .expect("reserved")
                .path()
                .file_name()
                .expect("file name")
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(names, ["family-001.otf", "family-002.otf"]);
}
