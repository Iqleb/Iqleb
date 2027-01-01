use super::error::CaptionError;
use super::model::{Captions, Span, Style};
use super::timestamp;
use crate::rich_content::is_xml_character;

const HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<tt xmlns=\"http://www.w3.org/ns/ttml\" xmlns:tts=\"http://www.w3.org/ns/ttml#styling\" xml:lang=\"\">\n  <body>\n    <div>\n";

pub(super) fn unwritable_characters(captions: &Captions) -> u64 {
    captions
        .cues
        .iter()
        .flat_map(|cue| &cue.spans)
        .map(|span| match span {
            Span::Text(text) => text.chars().filter(|c| !is_xml_character(*c)).count() as u64,
            _ => 0,
        })
        .sum()
}

fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#13;"),
            c if !is_xml_character(c) => {}
            c => out.push(c),
        }
    }
}

fn attribute(style: Style) -> &'static str {
    match style {
        Style::Italic => " tts:fontStyle=\"italic\"",
        Style::Bold => " tts:fontWeight=\"bold\"",
        Style::Underline => " tts:textDecoration=\"underline\"",
    }
}

fn write_text(spans: &[Span]) -> String {
    let mut out = String::new();
    let mut active = [0u32; 3];
    for span in spans {
        match span {
            Span::Open(style) => active[*style as usize] += 1,
            Span::Close(style) => {
                active[*style as usize] = active[*style as usize].saturating_sub(1)
            }
            Span::Text(text) => {
                let styles: String = [Style::Italic, Style::Bold, Style::Underline]
                    .into_iter()
                    .filter(|style| active[*style as usize] > 0)
                    .map(attribute)
                    .collect();
                for (at, line) in text.split('\n').enumerate() {
                    if at > 0 {
                        out.push_str("<br/>");
                    }
                    if line.is_empty() {
                        continue;
                    }
                    match styles.is_empty() {
                        true => escape(line, &mut out),
                        false => {
                            out.push_str(&format!("<span{styles}>"));
                            escape(line, &mut out);
                            out.push_str("</span>");
                        }
                    }
                }
            }
        }
    }
    out
}

fn collapses(spans: &[Span]) -> bool {
    let text: String = spans
        .iter()
        .filter_map(|span| match span {
            Span::Text(text) => Some(text.as_str()),
            _ => None,
        })
        .flat_map(str::chars)
        .filter(|c| is_xml_character(*c))
        .collect();
    text.contains(['\t', '\r'])
        || text
            .split('\n')
            .any(|line| line.starts_with(' ') || line.ends_with(' ') || line.contains("  "))
}

pub fn write_ttml(captions: &Captions) -> Result<String, CaptionError> {
    let mut out = String::from(HEADER);
    for (index, cue) in captions.cues.iter().enumerate() {
        let format = |at| timestamp::within_clock_range(index + 1, at, timestamp::format_vtt);
        let space = if collapses(&cue.spans) {
            " xml:space=\"preserve\""
        } else {
            ""
        };
        out.push_str(&format!(
            "      <p begin=\"{}\" end=\"{}\"{space}>{}</p>\n",
            format(cue.start)?,
            format(cue.end)?,
            write_text(&cue.spans)
        ));
    }
    out.push_str("    </div>\n  </body>\n</tt>\n");
    Ok(out)
}
