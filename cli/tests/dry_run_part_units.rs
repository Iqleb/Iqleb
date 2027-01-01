use crate::common;

use common::{iqleb, stdout_of};
use std::path::Path;

const DECK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../core/tests/fixtures/deck-render/decks/multi-slide.pptx"
);

const PDF: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../core/tests/fixtures/pdf/rectangular-table.pdf"
);

fn plan(dir: &Path, args: &[&str]) -> String {
    let output = iqleb()
        .current_dir(dir)
        .args(["convert", "--dry-run"])
        .args(args)
        .output()
        .unwrap();
    stdout_of(&output)
}

#[test]
fn the_plan_of_a_deck_lists_slides_that_are_never_blank() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::copy(DECK, dir.path().join("deck.pptx")).unwrap();
    let args = ["deck.pptx", "--page", "all", "--to", "png"];
    let text = plan(dir.path(), &args);
    assert!(
        text.contains("deck.pptx [slide '1'] → deck-001.png (would convert)"),
        "{text}"
    );
    let json: serde_json::Value =
        serde_json::from_str(&plan(dir.path(), &[&args[..], &["--json"]].concat())).unwrap();
    let first = &json["results"][0];
    assert_eq!(first["unit"], "slide", "{json}");
    assert!(first.get("blank").is_none(), "{json}");
}

#[test]
fn the_plan_of_a_pdf_lists_tables() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::copy(PDF, dir.path().join("report.pdf")).unwrap();
    let text = plan(dir.path(), &["report.pdf", "--table", "all", "--to", "csv"]);
    assert!(
        text.contains("report.pdf [table 'p1-t1'] → report-p1-t1.csv (would convert; blank: unknown until read)"),
        "{text}"
    );
}
