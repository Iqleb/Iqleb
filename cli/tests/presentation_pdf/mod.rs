use std::path::{Path, PathBuf};

use crate::common::{core_fixture, iqleb, stderr_of, stdout_of};

fn copied(directory: &Path, deck: &str) -> PathBuf {
    let source = core_fixture(deck);
    let path = directory.join(source.file_name().unwrap());
    std::fs::copy(&source, &path).expect("copy deck");
    path
}

#[test]
fn a_deck_converts_to_pdf_and_says_the_route_is_beta() {
    let directory = tempfile::tempdir().expect("tempdir");
    let input = copied(directory.path(), "pptx/powerpoint-shaped.pptx");
    let output = iqleb()
        .arg("convert")
        .arg(&input)
        .args(["--to", "pdf"])
        .output()
        .expect("run convert");
    assert!(output.status.success(), "{}", stderr_of(&output));
    let stderr = stderr_of(&output);
    assert!(
        stderr.contains("beta route: pptx to pdf runs normally but is still maturing"),
        "{stderr}"
    );
    assert!(stderr.contains("beta-routes.md#pptx-to-pdf"), "{stderr}");
    assert!(stdout_of(&output).contains("4 slides on 4 pages"));
    assert!(stderr.contains("chart on slide 3"), "{stderr}");
    let bytes = std::fs::read(directory.path().join("powerpoint-shaped.pdf")).expect("the PDF");
    assert!(bytes.starts_with(b"%PDF-1.7"));
}

#[test]
fn a_slide_show_reaches_pdf_through_an_output_name() {
    let directory = tempfile::tempdir().expect("tempdir");
    let input = copied(directory.path(), "pptx/arabic-hebrew-slideshow.ppsx");
    let target = directory.path().join("show.pdf");
    let output = iqleb()
        .arg("convert")
        .arg(&input)
        .arg("-o")
        .arg(&target)
        .output()
        .expect("run convert");
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(std::fs::read(&target)
        .expect("the PDF")
        .starts_with(b"%PDF-"));
}

#[test]
fn the_json_result_names_the_slides_and_the_beta_tier() {
    let directory = tempfile::tempdir().expect("tempdir");
    let input = copied(directory.path(), "deck-render/decks/hidden-slide.pptx");
    let target = directory.path().join("hidden.pdf");
    let output = iqleb()
        .arg("convert")
        .arg(&input)
        .arg("-o")
        .arg(&target)
        .arg("--json")
        .output()
        .expect("run convert");
    assert!(output.status.success(), "{}", stderr_of(&output));
    let value: serde_json::Value = serde_json::from_str(&stdout_of(&output)).expect("JSON result");
    let result = &value["results"][0];
    assert_eq!(result["maturity"], "beta", "{value}");
    assert_eq!(result["document"]["pages"], 3, "{value}");
    assert_eq!(result["document"]["fidelity"], "slide-pages", "{value}");
    let notes = result["notes"].to_string();
    assert!(
        notes.contains("Hidden slides are included as authored: slide 2."),
        "{notes}"
    );
}

#[test]
fn fail_on_loss_refuses_a_deck_with_an_unsupported_object_and_keeps_the_destination() {
    let directory = tempfile::tempdir().expect("tempdir");
    let input = copied(directory.path(), "deck-render/decks/unsupported-chart.pptx");
    let target = directory.path().join("chart.pdf");
    std::fs::write(&target, b"previous").expect("existing destination");
    let output = iqleb()
        .arg("convert")
        .arg(&input)
        .arg("-o")
        .arg(&target)
        .args(["--fail-on-loss", "--overwrite"])
        .output()
        .expect("run convert");
    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains("slideObjectsUnsupported"),
        "{}",
        stderr_of(&output)
    );
    assert_eq!(std::fs::read(&target).expect("destination"), b"previous");
}

#[test]
fn page_options_are_refused_for_a_deck() {
    let directory = tempfile::tempdir().expect("tempdir");
    let input = copied(directory.path(), "pptx/keynote-shaped.pptx");
    let output = iqleb()
        .arg("convert")
        .arg(&input)
        .args(["--to", "pdf", "--page-size", "a4"])
        .output()
        .expect("run convert");
    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains("each page is the size of its slide"),
        "{}",
        stderr_of(&output)
    );
    assert!(!directory.path().join("keynote-shaped.pdf").exists());
}
