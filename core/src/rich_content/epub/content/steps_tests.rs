use std::fs::File;
use std::io::Write;

use zip::write::SimpleFileOptions;
use zip::ZipWriter;

use super::super::book::MAX_MODEL_NODES;
use super::super::{read_epub, EpubImportReport, EpubReadError};
use super::STEPS;
use crate::test_support::Xorshift;

const CONTAINER: &str =
    r#"<container><rootfiles><rootfile full-path="book.opf"/></rootfiles></container>"#;
const PACKAGE: &str = r#"<package version="3.0"><manifest><item id="c" href="PART" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c"/></spine></package>"#;

fn read(body: &str) -> (Result<EpubImportReport, EpubReadError>, u64) {
    read_part("chapter.xht", body)
}

fn read_part(part: &str, body: &str) -> (Result<EpubImportReport, EpubReadError>, u64) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("book.epub");
    let mut writer = ZipWriter::new(File::create(&path).expect("create book"));
    let chapter = format!("<html><body>{body}</body></html>");
    let package = PACKAGE.replace("PART", part);
    for (name, content) in [
        ("mimetype", "application/epub+zip"),
        ("META-INF/container.xml", CONTAINER),
        ("book.opf", package.as_str()),
        (part, chapter.as_str()),
    ] {
        writer
            .start_file(name, SimpleFileOptions::default())
            .expect("start entry");
        writer.write_all(content.as_bytes()).expect("write entry");
    }
    writer.finish().expect("finish book");
    STEPS.with(|steps| steps.set(0));
    let result = read_epub(&path);
    (result, STEPS.with(|steps| steps.get()))
}

fn assert_linear(family: fn(&mut Xorshift, usize) -> String) {
    let count = 400;
    let (book, at_n) = read(&family(&mut Xorshift(6549), count));
    let (_, at_8n) = read(&family(&mut Xorshift(6549), 8 * count));
    assert!(book.is_ok(), "{book:?}");
    assert!(at_n >= count as u64, "{at_n}");
    assert!(at_8n <= 8 * at_n + 64, "{at_n} then {at_8n}");
}

fn first_family(seed: &mut Xorshift, count: usize) -> String {
    let paragraphs: String = (0..count)
        .map(|_| format!("<p>{}</p>", seed.word(3)))
        .collect();
    let wrappers = count / 128;
    "<div>".repeat(wrappers) + &paragraphs + &"</div>".repeat(wrappers)
}

fn second_family(seed: &mut Xorshift, count: usize) -> String {
    let link = format!("<a href=\"https://example.com/{}\">", seed.word(count));
    let text = "a&amp;".repeat(count);
    format!("<p>{link}a</a>{link}{text}</a></p>")
}

fn third_family(seed: &mut Xorshift, count: usize) -> String {
    let first = "<td/>".repeat(count);
    let rows: String = (1..count)
        .map(|_| format!("<tr><td>{}</td></tr>", seed.word(1)))
        .collect();
    format!("<table><tr>{first}</tr>{rows}</table>")
}

fn assert_limit(result: Result<EpubImportReport, EpubReadError>) {
    let error = result.expect_err("the book is over a limit");
    assert_eq!(error.kind(), "limit-exceeded", "{error}");
}

#[test]
fn first_seeded_family_steps_grow_linearly() {
    assert_linear(first_family);
}

#[test]
fn second_seeded_family_steps_grow_linearly() {
    assert_linear(second_family);
}

#[test]
fn third_seeded_family_steps_grow_linearly() {
    assert_linear(third_family);
}

#[test]
fn a_seeded_book_over_a_limit_is_refused_before_the_work() {
    let cells = "<td colspan=\"64\"/>".repeat(MAX_MODEL_NODES as usize / 8);
    let (result, steps) = read(&format!("<table><tr>{cells}</tr></table>"));
    assert_limit(result);
    assert!(steps <= MAX_MODEL_NODES, "{steps}");
}

#[test]
fn a_seeded_paragraph_over_a_limit_is_refused_before_the_work() {
    let runs = "a<b>a</b>".repeat(MAX_MODEL_NODES as usize);
    let (result, steps) = read(&format!("<p>{runs}</p>"));
    assert_limit(result);
    assert!(steps <= 3 * MAX_MODEL_NODES, "{steps}");
}

#[test]
fn a_seeded_book_over_a_byte_limit_is_refused() {
    let word = Xorshift(6549).word(1 << 19);
    let runs = "a<b>a</b>".repeat(40);
    let (result, _) = read(&format!(
        "<p><a href=\"https://example.com/{word}\" title=\"{word}\">{runs}</a></p>"
    ));
    assert_limit(result);
}

#[test]
fn a_seeded_part_over_a_byte_limit_is_refused() {
    let folder = format!("{}/", Xorshift(6549).word(240)).repeat(4);
    let body: String = (0..80_000)
        .map(|index| format!("<img src=\"{index}\"/>"))
        .collect();
    let (result, _) = read_part(&format!("{folder}chapter.xht"), &format!("<p>a</p>{body}"));
    assert_limit(result);
}

#[test]
fn nested_reversed_lists_need_at_most_one_extra_walk() {
    let nested = "<ol reversed=\"\"><li>x".repeat(10)
        + r#"<ol reversed="">"#
        + &"<li>text</li>".repeat(400)
        + "</ol>"
        + &"</li></ol>".repeat(10);
    let (book, forward) = read(&nested.replace(" reversed=\"\"", ""));
    book.unwrap();
    let (book, reversed) = read(&nested);
    book.unwrap();
    assert!(reversed <= 2 * forward, "{forward} then {reversed}");
}
