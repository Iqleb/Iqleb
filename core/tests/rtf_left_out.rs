use std::collections::BTreeSet;

use crate::common::reason_locales::assert_reasons;
use crate::common::write_file;
use crate::rtf_support::{count, fixture};

use iqleb_core::rich_content::{read_rtf_bytes, Diagnostic, Document};
use iqleb_core::{split_notes, Note};

fn read_bytes(bytes: &[u8]) -> Document {
    read_rtf_bytes(bytes).unwrap().document
}

fn left_out(document: &Document) -> Vec<&Diagnostic> {
    document
        .diagnostics
        .iter()
        .filter(|diagnostic| {
            diagnostic
                .reason
                .as_ref()
                .is_some_and(|reason| reason.id == "content-left-out")
        })
        .collect()
}

#[test]
fn unknown_groups_with_content_are_counted_by_name() {
    let document = read_bytes(
        br"{\rtf1 a{\*\annotation one}{\*\annotation{\b two}}{\*\sticker\'e9}{\*\shapea\emdash}{\*\shapeb\u233?}\par}",
    );
    assert_eq!(count(&document, "annotation"), 2);
    assert_eq!(count(&document, "sticker"), 1);
    assert_eq!(count(&document, "shapea"), 1);
    assert_eq!(count(&document, "shapeb"), 1);
    assert_reasons(&document.diagnostics, &mut BTreeSet::new());
}

#[test]
fn an_escaped_character_is_content() {
    let document = read_bytes(br"{\rtf1{\*\sticker\{}\par}");
    assert_eq!(count(&document, "sticker"), 1);
}

#[test]
fn groups_without_content_or_outside_the_body_stay_silent() {
    let document = read_bytes(
        br"{\rtf1{\fonttbl{\f0{\*\panose 020206}{\*\falt Other}Times;}}{\*\expandedcolortbl;;}{\*\wgrffmtfilter 013f}{\*\pgdsctbl{\pgdsc0 Default;}}{\*\unknown\b0 ; }{\*\docvar {a}{b}}{\*\htmltag64 <p>}{\*\mvfmf move}{\*\protstart 01}text\par}",
    );
    assert!(left_out(&document).is_empty(), "{:?}", document.diagnostics);
}

#[test]
fn only_sixteen_names_are_listed() {
    let groups: String = (b'a'..=b't')
        .map(|letter| format!("{{\\*\\zz{} x}}", letter as char))
        .collect();
    let document = read_bytes(format!("{{\\rtf1{groups}\\par}}").as_bytes());
    assert_eq!(left_out(&document).len(), 17);
    assert_eq!(count(&document, "other groups"), 4);
}

#[test]
fn the_unknown_group_of_the_dropped_content_fixture_is_counted() {
    let document = read_bytes(&fixture("dropped_content"));
    assert_eq!(count(&document, "unknowndest"), 1);
}

#[test]
fn checked_in_clean_fixtures_raise_nothing() {
    let corpus = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fuzz/corpus/rtf_import");
    let mut checked = 0;
    for entry in std::fs::read_dir(corpus).unwrap() {
        let path = entry.unwrap().path();
        let Some(name) = path.file_stem().and_then(|name| name.to_str()) else {
            continue;
        };
        if name == "dropped_content" || path.extension().is_none_or(|extension| extension != "rtf")
        {
            continue;
        }
        let Ok(report) = read_rtf_bytes(&fixture(name)) else {
            continue;
        };
        checked += 1;
        assert!(left_out(&report.document).is_empty(), "{name}");
    }
    assert!(checked > 0);
}

#[test]
fn fail_on_loss_refuses_the_left_out_content() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_file(
        directory.path(),
        "in.rtf",
        br"{\rtf1 a{\*\annotation b}\par}",
    );
    let output = directory.path().join("out.md");
    let mut options = crate::common::options::options_for(iqleb_core::OutputFormat::Markdown);
    options.fail_on_loss = true;
    let error = iqleb_core::convert(&input, &output, &options, &mut |_| {}).unwrap_err();
    assert!(error.to_string().contains("unsupported-content"), "{error}");
    assert!(!output.exists());
}

#[test]
fn any_reader_can_raise_the_note_with_a_bounded_name() {
    let (texts, details) = split_notes([Note::content_left_out(&"x".repeat(500), 3)]);
    assert_eq!(details[0].kind.code(), "contentLeftOut");
    assert_eq!(details[0].count, Some(3));
    assert!(details[0].key.as_ref().unwrap().chars().count() < 200);
    assert!(texts[0].starts_with("Left out x"), "{}", texts[0]);
    assert!(details[0].kind.is_loss());
}

#[test]
fn control_and_direction_characters_in_a_name_are_not_shown() {
    let (_, details) = split_notes([Note::content_left_out("a\n\u{202e}b", 1)]);
    assert_eq!(details[0].key.as_deref(), Some("a__b"));
}
