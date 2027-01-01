use super::markup::nonempty_lines;
use super::model::{Captions, Cue, Span};

pub(super) fn cue_text(cue: &Cue) -> String {
    let text: String = cue
        .spans
        .iter()
        .filter_map(|span| match span {
            Span::Text(text) => Some(text.as_str()),
            _ => None,
        })
        .collect();
    nonempty_lines(&text)
}

pub fn write_plain_text(captions: &Captions) -> String {
    let cues: Vec<String> = captions
        .cues
        .iter()
        .map(cue_text)
        .filter(|text| !text.is_empty())
        .collect();
    match cues.is_empty() {
        true => String::new(),
        false => cues.join("\n\n") + "\n",
    }
}
