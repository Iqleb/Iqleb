use std::cell::Cell;
use std::rc::Rc;

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{
    BufferQueue, TagToken, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};
use html5ever::tree_builder::{TreeBuilder, TreeBuilderOpts};
use html5ever::TokenizerResult;

mod reader_seed;

use reader_seed::{words, NAMES};

use super::dom::{Budget, NodeId, Sink, STEPS};
use super::{read_html_bytes, HtmlImportReport, HtmlReadError};
use crate::test_support::Xorshift;

struct Widest {
    tree: TreeBuilder<NodeId, Sink>,
    widest: Cell<usize>,
}

impl TokenSink for Widest {
    type Handle = NodeId;

    fn process_token(&self, token: Token, line: u64) -> TokenSinkResult<NodeId> {
        if let TagToken(tag) = &token {
            self.widest.set(self.widest.get().max(tag.attrs.len()));
        }
        self.tree.process_token(token, line)
    }

    fn adjusted_current_node_present_but_not_in_html_namespace(&self) -> bool {
        self.tree
            .adjusted_current_node_present_but_not_in_html_namespace()
    }
}

fn widest_tag(page: &str) -> usize {
    let options = TreeBuilderOpts {
        scripting_enabled: false,
        ..TreeBuilderOpts::default()
    };
    let sink = Widest {
        tree: TreeBuilder::new(Sink::new(Rc::new(Budget::default())), options),
        widest: Cell::new(0),
    };
    let tokenizer = Tokenizer::new(sink, TokenizerOpts::default());
    let input = BufferQueue::default();
    input.push_back(StrTendril::from_slice(page));
    while !matches!(tokenizer.feed(&input), TokenizerResult::Done) {}
    tokenizer.sink.widest.get()
}

fn read(body: &str) -> Result<HtmlImportReport, HtmlReadError> {
    read_html_bytes(format!("<html><body>{body}").as_bytes(), &|| false)
}

fn exceeded(body: &str) -> Option<&'static str> {
    match read(body) {
        Err(HtmlReadError::LimitExceeded { resource, .. }) => Some(resource),
        _ => None,
    }
}

fn assert_agrees_with_the_parser(page: &str) -> bool {
    let widest = widest_tag(&format!("<html><body>{page}"));
    let expected = (widest > 2_000).then_some("attributes of one tag");
    let start: String = page.replace("  ", "").chars().take(160).collect();
    assert_eq!(exceeded(page), expected, "{widest} {start:?}");
    expected.is_some()
}

#[test]
fn seeded_openings_are_read_as_the_parser_reads_them() {
    let mut seed = Xorshift(6282);
    let mut refused = 0;
    for _ in 0..1_500 {
        refused += usize::from(assert_agrees_with_the_parser(&seed.opening()));
    }
    assert!((150..1_350).contains(&refused), "{refused}");
}

#[test]
fn seeded_pages_are_refused_only_for_what_the_parser_builds() {
    let mut seed = Xorshift(7356);
    let mut refused = 0;
    for _ in 0..400 {
        let page = seed.page();
        refused += usize::from(assert_agrees_with_the_parser(&page));
    }
    assert!((40..360).contains(&refused), "{refused}");
}

#[test]
fn a_seeded_page_holds_a_bounded_number_of_names() {
    let page =
        |count: usize| -> String { (0..count).map(|at| format!("<x{at}></x{at}>")).collect() };
    assert_eq!(exceeded(&page(900)), None);
    assert_eq!(exceeded(&page(1_100)), Some("element names"));
}

#[test]
fn a_seeded_page_takes_steps_in_line_with_its_size() {
    let work = |count: usize| {
        let page = format!("<p><b{}>x</p>{}", words(count), "<p>x</p>".repeat(count));
        STEPS.with(|steps| steps.set(0));
        assert_eq!(exceeded(&page), None);
        STEPS.with(Cell::get)
    };
    let (small, large) = (work(100), work(800));
    assert!(small > 0);
    assert!(large <= small * 9, "{small} {large}");
}

#[test]
fn seeded_nesting_is_bounded_in_every_element() {
    for name in NAMES {
        let page = format!("<{name}>").repeat(3_000);
        assert!(matches!(exceeded(&page), None | Some("nesting depth")));
    }
    assert_eq!(exceeded(&"<template>".repeat(300)), Some("nesting depth"));
    assert_eq!(exceeded(&"<template>".repeat(200)), None);
}

#[test]
fn seeded_pages_stop_at_the_nesting_limit() {
    let mut seed = Xorshift(7356);
    let names: String = (0..1_100).map(|at| format!("<x{at}></x{at}>")).collect();
    for _ in 0..12 {
        let page = seed.repeated(1_000) + &names;
        assert_eq!(exceeded(&page), Some("nesting depth"));
    }
}

#[test]
fn seeded_pages_stop_at_the_step_limit() {
    let mut seed = Xorshift(7356);
    for _ in 0..12 {
        let (start, text) = seed.spread();
        let page = |count: usize| start.repeat(500) + &text.repeat(count);
        assert_eq!(exceeded(&page(400)), None, "{start}");
        assert_eq!(exceeded(&page(1_100)), Some("formatting steps"), "{start}");
    }
}

#[test]
fn a_tag_at_the_limit_converts() {
    assert_eq!(exceeded(&format!("<p{}>x</p>", words(1_024))), None);
}

#[test]
fn a_byte_order_mark_inside_the_page_is_kept() {
    for body in ["<\u{feff}b>x", &format!("{}\u{feff}x", "y".repeat(4_096))] {
        let text: String = read(body)
            .unwrap()
            .document
            .sections
            .iter()
            .flat_map(|section| &section.blocks)
            .filter_map(|block| match block {
                super::super::DocumentBlock::Paragraph(paragraph) => Some(&paragraph.runs),
                _ => None,
            })
            .flatten()
            .map(|run| run.text.as_str())
            .collect();
        assert_eq!(text, body);
    }
}

#[test]
fn a_formatting_element_keeps_what_the_page_reads_from_it() {
    let link = "href=\"https://example.com/\" title=\"t\" onclick=\"x\"";
    assert_eq!(
        read(&format!("<p><a {link}>link</a></p>")),
        read(&format!("<p><a{} {link}>link</a></p>", words(40)))
    );
}

#[test]
fn events_of_a_formatting_element_are_all_counted() {
    let events = |tag: &str| {
        let names: String = (b'a'..=b'z')
            .map(|end| format!(" on{}", char::from(end)))
            .collect();
        read(&format!("<p><{tag}{names}>x</{tag}></p>"))
            .unwrap()
            .document
            .diagnostics
    };
    assert_eq!(events("b"), events("span"));
}

#[test]
fn links_count_toward_their_limit() {
    let target = "target".repeat(100);
    let page = |pieces: usize| {
        format!(
            "<p><a href=\"https://example.org/{target}\">{}</a></p>",
            "<b>b</b>p".repeat(pieces)
        )
    };
    let read = |pieces| read_html_bytes(page(pieces).as_bytes(), &|| false);
    assert!(read(100).is_ok());
    assert!(matches!(
        read(2_000),
        Err(HtmlReadError::LimitExceeded {
            resource: "link bytes",
            ..
        })
    ));
}
