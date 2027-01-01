use std::path::{Path, PathBuf};

use crate::known_outputs::OutputLookup;
use crate::test_support::file_names;

use super::*;

const IMAGE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/icons/32x32.png");

fn images(dir: &Path, names: &[&str]) -> Vec<PathBuf> {
    names
        .iter()
        .map(|name| {
            let path = dir.join(name);
            std::fs::copy(IMAGE, &path).expect("copy image");
            path
        })
        .collect()
}

fn options() -> ConvertOptions {
    ConvertOptions {
        to: OutputFormat::Pdf,
        ..ConvertOptions::default()
    }
}

fn combine(
    inputs: &[PathBuf],
    known: &KnownOutputs,
    cancellation: &ConversionCancellation,
) -> Result<serde_json::Value, serde_json::Value> {
    combine_into_pdf(
        inputs,
        &options(),
        &Default::default(),
        known,
        cancellation,
        |_| {},
    )
    .map(|outcome| serde_json::to_value(outcome).expect("serialize outcome"))
    .map_err(|error| serde_json::to_value(error).expect("serialize error"))
}

#[test]
fn images_combine_into_one_pdf_named_after_the_first_and_recorded_for_open() {
    let dir = tempfile::tempdir().unwrap();
    let inputs = images(dir.path(), &["holiday.png", "beach.png"]);
    let known = KnownOutputs::default();

    let outcome = combine(&inputs, &known, &ConversionCancellation::new()).unwrap();

    let output = dir.path().join("holiday-combined.pdf");
    assert_eq!(outcome["outputPath"], output.display().to_string());
    assert_eq!(outcome["document"]["pages"], 2);
    assert_eq!(outcome["document"]["fidelity"], "image-pages");
    assert!(std::fs::read(&output).unwrap().starts_with(b"%PDF-"));
    assert_eq!(
        known.lookup(&output.display().to_string()),
        OutputLookup::Known
    );
}

#[test]
fn an_existing_combined_pdf_is_kept_and_the_new_one_takes_the_next_name() {
    let dir = tempfile::tempdir().unwrap();
    let inputs = images(dir.path(), &["holiday.png", "beach.png"]);
    let existing = dir.path().join("holiday-combined.pdf");
    std::fs::write(&existing, b"keep me").unwrap();

    let outcome = combine(
        &inputs,
        &KnownOutputs::default(),
        &ConversionCancellation::new(),
    )
    .unwrap();

    assert_eq!(
        outcome["outputPath"],
        dir.path()
            .join("holiday-combined (1).pdf")
            .display()
            .to_string()
    );
    assert_eq!(std::fs::read(&existing).unwrap(), b"keep me");
}

#[test]
fn a_cancelled_combine_publishes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let inputs = images(dir.path(), &["holiday.png", "beach.png"]);
    let known = KnownOutputs::default();
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();

    let error = combine(&inputs, &known, &cancellation).unwrap_err();

    assert_eq!(error["kind"], "cancelled");
    assert_eq!(file_names(dir.path()), ["beach.png", "holiday.png"]);
    assert_eq!(
        known.lookup(
            &dir.path()
                .join("holiday-combined.pdf")
                .display()
                .to_string()
        ),
        OutputLookup::Unknown
    );
}

#[test]
fn combining_nothing_is_refused() {
    let error = combine(
        &[],
        &KnownOutputs::default(),
        &ConversionCancellation::new(),
    )
    .unwrap_err();
    assert_eq!(error["kind"], "internal");
}

#[test]
fn a_folder_named_like_an_image_among_the_inputs_is_refused_as_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    let mut inputs = images(dir.path(), &["a.png"]);
    let folder = dir.path().join("b.png");
    std::fs::create_dir(&folder).unwrap();
    inputs.push(folder.clone());

    let error = combine(
        &inputs,
        &KnownOutputs::default(),
        &ConversionCancellation::new(),
    )
    .expect_err("folder");

    assert_eq!(error["kind"], "input-is-folder");
    assert_eq!(error["fields"]["path"], folder.display().to_string());
    assert_eq!(file_names(dir.path()), ["a.png", "b.png"]);
}

#[test]
fn a_combined_pdf_saved_in_a_chosen_folder_records_that_folder_for_show_in_folder() {
    let dir = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let inputs = images(dir.path(), &["holiday.png", "beach.png"]);
    let folders = crate::known_folders::KnownFolders::default();
    folders.record(out.path());
    let saving = serde_json::from_value::<crate::inputs::saving::SavingArgs>(
        serde_json::json!({ "folder": out.path().display().to_string() }),
    )
    .unwrap()
    .checked(&folders)
    .unwrap();
    let known = KnownOutputs::default();

    combine_into_pdf(
        &inputs,
        &options(),
        &saving,
        &known,
        &ConversionCancellation::new(),
        |_| {},
    )
    .unwrap();

    assert_eq!(
        known.lookup(&out.path().display().to_string()),
        OutputLookup::Known
    );
}
