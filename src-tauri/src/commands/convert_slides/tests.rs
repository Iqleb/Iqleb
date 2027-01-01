use std::path::{Path, PathBuf};

use iqleb_core::{ConversionCancellation, OutputFormat};

use super::*;
use crate::test_support::{cancelling_after, file_names};

const DECK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../core/tests/fixtures/deck-render/decks/multi-slide.pptx"
);
const SINGLE_SLIDE_DECK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../core/tests/fixtures/deck-render/decks/bullets.pptx"
);

fn at_the_default_ceiling<T>(plan: impl FnOnce() -> T) -> T {
    let _guard = crate::commands::FD_HEAVY_TESTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    plan()
}

fn copy_deck(dir: &Path, source: &str) -> PathBuf {
    let deck = dir.join("deck.pptx");
    std::fs::copy(source, &deck).expect("copy deck");
    deck
}

fn run(
    dir: &Path,
    cancel_after: Option<usize>,
    keep_partial: bool,
) -> (Vec<serde_json::Value>, Vec<String>) {
    let deck = copy_deck(dir, DECK);
    let cancellation = ConversionCancellation::new();
    let planned = at_the_default_ceiling(|| {
        plan_slides(&deck, OutputFormat::Png, &cancellation, &Default::default())
    })
    .expect("plan slides");
    let template = ConvertOptions {
        to: OutputFormat::Png,
        ..ConvertOptions::default()
    };
    let outcomes = cancelling_after(cancel_after, &cancellation, |sink| {
        convert_planned(&deck, &planned, 1, &template, sink, keep_partial)
    });
    drop(planned);
    (outcomes, file_names(dir))
}

#[test]
fn every_slide_gets_its_own_zero_padded_output_beside_the_deck() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (outcomes, files) = run(dir.path(), None, false);
    assert_eq!(outcomes.len(), 5);
    assert!(
        outcomes.iter().all(|outcome| outcome["ok"] == true),
        "{outcomes:?}"
    );
    assert_eq!(
        files,
        [
            "deck-001.png",
            "deck-002.png",
            "deck-003.png",
            "deck-004.png",
            "deck-005.png",
            "deck.pptx"
        ]
    );
    for (index, outcome) in outcomes.iter().enumerate() {
        assert_eq!(outcome["input"], format!("{:03}", index + 1));
        assert!(outcome["notes"].as_array().is_none_or(|notes| notes
            .iter()
            .all(|note| !note.as_str().unwrap_or_default().contains("holds 5 slides"))));
    }
}

#[test]
fn an_existing_slide_image_is_never_overwritten_or_removed() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(dir.path().join("deck-001.png"), b"mine").expect("write existing");
    let (outcomes, files) = run(dir.path(), Some(2), false);
    assert_eq!(
        std::fs::read(dir.path().join("deck-001.png")).expect("read existing"),
        b"mine"
    );
    assert!(files.contains(&"deck-001.png".to_owned()), "{files:?}");
    assert!(
        outcomes.iter().all(|outcome| outcome["ok"] == false),
        "{outcomes:?}"
    );
}

#[test]
fn cancelling_between_slides_removes_the_slides_already_written() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (outcomes, files) = run(dir.path(), Some(2), false);
    assert_eq!(files, ["deck.pptx"]);
    assert_eq!(outcomes.len(), 5);
    for outcome in &outcomes {
        assert_eq!(outcome["ok"], false, "{outcome}");
        assert_eq!(outcome["error"]["kind"], "cancelled", "{outcome}");
        assert!(outcome.get("outputPath").is_none(), "{outcome}");
    }
}

#[test]
fn keeping_partial_output_keeps_the_slides_written_before_a_cancel() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (outcomes, files) = run(dir.path(), Some(2), true);
    assert_eq!(files, ["deck-001.png", "deck-002.png", "deck.pptx"]);
    assert_eq!(outcomes[0]["ok"], true, "{}", outcomes[0]);
    assert_eq!(outcomes[1]["ok"], true, "{}", outcomes[1]);
    for outcome in &outcomes[2..] {
        assert_eq!(outcome["error"]["kind"], "cancelled", "{outcome}");
    }
}

#[test]
fn a_run_cancelled_before_it_starts_writes_nothing() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (outcomes, files) = run(dir.path(), Some(0), false);
    assert_eq!(files, ["deck.pptx"]);
    for outcome in &outcomes {
        assert_eq!(outcome["error"]["kind"], "cancelled", "{outcome}");
    }
}

#[test]
fn a_target_that_is_not_an_image_is_refused_before_any_reservation() {
    let dir = tempfile::tempdir().expect("temp dir");
    let deck = copy_deck(dir.path(), DECK);
    let error = plan_slides(
        &deck,
        OutputFormat::Csv,
        &ConversionCancellation::new(),
        &Default::default(),
    )
    .map(|planned| planned.len())
    .expect_err("refused");
    assert_eq!(error.kind, "unsupported-conversion");
    assert_eq!(file_names(dir.path()), ["deck.pptx"]);
}

#[test]
fn a_macro_enabled_deck_is_refused_by_name_before_any_reservation() {
    let dir = tempfile::tempdir().expect("temp dir");
    let deck = dir.path().join("deck.pptm");
    std::fs::copy(DECK, &deck).expect("copy deck");
    let error = plan_slides(
        &deck,
        OutputFormat::Png,
        &ConversionCancellation::new(),
        &Default::default(),
    )
    .map(|planned| planned.len())
    .expect_err("refused");
    assert_eq!(error.kind, "document-refused");
    assert_eq!(file_names(dir.path()), ["deck.pptm"]);
}

#[test]
fn a_one_slide_deck_plans_one_output() {
    let dir = tempfile::tempdir().expect("temp dir");
    let deck = copy_deck(dir.path(), SINGLE_SLIDE_DECK);
    let planned = at_the_default_ceiling(|| {
        plan_slides(
            &deck,
            OutputFormat::Jpeg,
            &ConversionCancellation::new(),
            &Default::default(),
        )
    })
    .expect("plan slides");
    assert_eq!(planned.len(), 1);
}
