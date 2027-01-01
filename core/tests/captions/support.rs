use std::path::PathBuf;

use iqleb_core::subtitle::{Captions, Construct, Span, Style};

pub fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("captions")
        .join(name)
}

pub fn fixture_text(name: &str) -> String {
    std::fs::read_to_string(fixture(name)).unwrap()
}

pub fn count(captions: &Captions, construct: Construct) -> u64 {
    captions
        .constructs()
        .into_iter()
        .find(|(found, _)| *found == construct)
        .map_or(0, |(_, count)| count)
}

pub fn text(spans: &[Span]) -> String {
    spans
        .iter()
        .map(|span| match span {
            Span::Text(text) => text.clone(),
            Span::Open(style) => format!("<{}>", style.tag()),
            Span::Close(style) => format!("</{}>", style.tag()),
        })
        .collect()
}

pub fn timed(captions: &Captions) -> Vec<(u64, u64, String)> {
    captions
        .cues
        .iter()
        .map(|cue| (cue.start, cue.end, text(&cue.spans)))
        .collect()
}

pub fn italic(text: &str) -> Vec<Span> {
    vec![
        Span::Open(Style::Italic),
        Span::Text(text.to_owned()),
        Span::Close(Style::Italic),
    ]
}
