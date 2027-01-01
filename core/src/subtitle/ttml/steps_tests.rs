use super::{parse_ttml, STEPS};
use crate::subtitle::{Captions, Span, Style};
use crate::test_support::Xorshift;

fn piece(seed: &mut Xorshift) -> String {
    let look = [
        "fontStyle=\"italic\"",
        "fontWeight=\"bold\"",
        "textDecoration=\"underline\"",
    ][(seed.next() % 3) as usize];
    let text = ["a", " ", "b ", ""][(seed.next() % 4) as usize];
    format!("<span tts:{look}>{text}</span><br/>")
}

fn below(seed: &mut Xorshift, limit: u64) -> u64 {
    seed.next() % limit
}

fn look(seed: &mut Xorshift) -> &'static str {
    [
        "fontStyle=\"italic\"",
        "fontStyle=\"normal\"",
        "fontWeight=\"bold\"",
        "fontWeight=\"normal\"",
        "textDecoration=\"underline\"",
        "textDecoration=\"noUnderline\"",
    ][below(seed, 6) as usize]
}

fn tree(seed: &mut Xorshift, depth: u64) -> String {
    let outer = look(seed);
    let inner: String = (0..below(seed, 4))
        .map(|_| {
            if depth > 0 && below(seed, 2) == 0 {
                tree(seed, depth - 1)
            } else {
                ["a", " ", "", "<br/>", "b<!---->c", "&amp;", "<![CDATA[ ]]>"]
                    [below(seed, 7) as usize]
                    .to_owned()
            }
        })
        .collect();
    format!("<span tts:{outer}>{inner}</span>")
}

fn parse(paragraph: &str) -> (Captions, usize) {
    let file = format!(
        "<tt xmlns=\"http://www.w3.org/ns/ttml\" xmlns:tts=\"http://www.w3.org/ns/ttml#styling\"><body><div><p begin=\"1s\" end=\"2s\">{paragraph}</p></div></body></tt>"
    );
    STEPS.with(|steps| steps.set(0));
    let captions = parse_ttml(&file).unwrap();
    (captions, STEPS.with(std::cell::Cell::get))
}

#[test]
fn a_seeded_paragraph_takes_steps_in_line_with_the_file() {
    grows_in_line(|count| {
        let mut seed = Xorshift(7104);
        (0..count).map(|_| piece(&mut seed)).collect()
    });
}

fn grows_in_line(paragraph: impl Fn(usize) -> String) {
    let (small, large) = (parse(&paragraph(500)).1, parse(&paragraph(4000)).1);
    assert!(small >= 500, "{small}");
    assert!(large <= small * 9, "{small} {large}");
}

#[test]
fn a_seeded_run_of_looks_that_add_no_text_takes_steps_in_line_with_the_file() {
    grows_in_line(|count| {
        let mut seed = Xorshift(7403);
        let pieces: String = (0..count)
            .map(|_| {
                let (outer, inner) = (look(&mut seed), look(&mut seed));
                format!("<span tts:{outer}> <span tts:{inner}/><span tts:{inner}></span></span><!----> ")
            })
            .collect();
        format!("a{pieces}")
    });
}

#[test]
fn a_seeded_tree_of_looks_takes_steps_in_line_with_the_file() {
    grows_in_line(|count| {
        let mut seed = Xorshift(7403);
        let pieces: String = (0..count).map(|_| tree(&mut seed, 4) + "d").collect();
        format!(
            "a<span tts:fontStyle=\"italic\" tts:fontWeight=\"bold\" tts:textDecoration=\"underline\">{pieces}</span>"
        )
    });
}

#[test]
fn a_line_break_trims_the_space_before_it_and_keeps_the_markup() {
    let (captions, _) =
        parse("one <span tts:fontWeight=\"bold\">two </span><br/><span tts:fontStyle=\"italic\">three<br/> </span> ");
    assert_eq!(
        captions.cues[0].spans,
        [
            Span::Text("one ".to_owned()),
            Span::Open(Style::Bold),
            Span::Text("two".to_owned()),
            Span::Close(Style::Bold),
            Span::Text("\n".to_owned()),
            Span::Open(Style::Italic),
            Span::Text("three\n".to_owned()),
            Span::Close(Style::Italic),
        ]
    );
}

#[test]
fn a_piece_that_holds_only_a_space_before_a_line_break_leaves_no_empty_text() {
    let (captions, _) = parse("one<span tts:fontWeight=\"bold\"> </span><br/>two");
    assert_eq!(
        captions.cues[0].spans,
        [
            Span::Text("one".to_owned()),
            Span::Open(Style::Bold),
            Span::Close(Style::Bold),
            Span::Text("\ntwo".to_owned()),
        ]
    );
}
