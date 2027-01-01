use super::super::{read_fb2_bytes, Fb2ImportReport};
use super::{MAX_REFERENCE_BYTES, STEPS};
use crate::document_security::{SafetyError, WorkControl, XmlLimits};
use crate::rich_content::DocumentBlock;
use crate::test_support::Xorshift;

fn read(paragraph: &str) -> (Result<Fb2ImportReport, SafetyError>, u64) {
    read_book("", paragraph)
}

fn read_book(title: &str, paragraph: &str) -> (Result<Fb2ImportReport, SafetyError>, u64) {
    let book =
        format!("<FictionBook><description><title-info>{title}</title-info></description><body><section><p>{paragraph}</p></section></body></FictionBook>");
    STEPS.with(|steps| steps.set(0));
    let result = read_fb2_bytes(
        book.into_bytes(),
        &XmlLimits::default(),
        &WorkControl::default(),
    );
    (result, STEPS.with(std::cell::Cell::get))
}

fn first_family(seed: &mut Xorshift, count: usize) -> String {
    let link = format!("<a href=\"https://example.com/{}\">", seed.word(count));
    format!("{link}a</a>{link}{}</a>", "a&amp;".repeat(count))
}

fn second_family(seed: &mut Xorshift, count: usize) -> String {
    let link = format!("<a href=\"https://example.com/{}\">", seed.word(count));
    format!("{link}{}</a>", "<code>a</code>b".repeat(count))
}

fn third_family(seed: &mut Xorshift, count: usize) -> String {
    let title = seed.word(count);
    format!("<book-title>{title}</book-title>{}", "<id/>".repeat(count))
}

fn assert_linear(
    read: impl Fn(&mut Xorshift, usize) -> (Result<Fb2ImportReport, SafetyError>, u64),
) {
    let count = 400;
    let (book, at_n) = read(&mut Xorshift(7132), count);
    let (_, at_8n) = read(&mut Xorshift(7132), 8 * count);
    assert!(book.is_ok(), "{book:?}");
    assert!(at_n >= count as u64, "{at_n}");
    assert!(at_8n <= 8 * at_n + 64, "{at_n} then {at_8n}");
}

#[test]
fn the_first_seeded_family_takes_steps_in_line_with_the_file() {
    assert_linear(|seed, count| read(&first_family(seed, count)));
}

#[test]
fn the_third_seeded_family_takes_steps_in_line_with_the_file() {
    assert_linear(|seed, count| read_book(&third_family(seed, count), "a"));
}

#[test]
fn a_fourth_seeded_book_keeps_its_metadata_once() {
    let word = Xorshift(7132).word(9);
    let title = format!("<keywords><keywords>{word}, b</keywords></keywords>");
    let (book, _) = read_book(&title, "a");
    let metadata = book.expect("the book reads").document.metadata;
    assert_eq!(metadata.keywords, [word, "b".to_owned()]);
}

#[test]
fn the_second_seeded_family_is_refused_before_the_work() {
    let (result, steps) = read(&second_family(&mut Xorshift(7132), 1 << 14));
    let error = result.expect_err("the book is over the byte limit");
    assert_eq!(error.code().as_str(), "limit-exceeded");
    assert!(steps <= 2 * MAX_REFERENCE_BYTES, "{steps}");
}

#[test]
fn every_run_of_a_link_keeps_its_target_and_equal_links_join() {
    let link = "<a href=\"https://example.com/x\">";
    let (book, _) = read(&format!(
        "{link}a&amp;<code>b</code>c</a>{link}d</a><a href=\"#n\">e</a>f<a href=\"https://example.com/y\">g&amp;{link}h</a>i</a>"
    ));
    let document = book.expect("the book reads").document;
    let DocumentBlock::Paragraph(paragraph) = &document.sections[0].blocks[0] else {
        panic!("a paragraph");
    };
    let runs: Vec<_> = paragraph
        .runs
        .iter()
        .map(|run| {
            let target = run.link.as_ref().map(|link| link.target.as_str());
            (run.text.as_str(), target)
        })
        .collect();
    let target = Some("https://example.com/x");
    assert_eq!(
        runs,
        [
            ("a&", target),
            ("b", target),
            ("cd", target),
            ("ef", None),
            ("g&", Some("https://example.com/y")),
            ("h", target),
            ("i", Some("https://example.com/y")),
        ]
    );
}

#[test]
fn a_title_wrapped_in_a_paragraph_is_kept() {
    let (report, _) = read_book("<book-title><p>One</p></book-title>", "x");
    let title = report.unwrap().document.metadata.title;
    assert_eq!(title.as_deref(), Some("One"));
}

#[test]
fn a_title_keeps_the_text_before_and_after_inline_markup() {
    let title = "<book-title>One <emphasis>two</emphasis> three</book-title>";
    let (report, _) = read_book(title, "x");
    let title = report.unwrap().document.metadata.title;
    assert_eq!(title.as_deref(), Some("One two three"));
}
