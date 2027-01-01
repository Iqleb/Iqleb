use super::model::{Captions, Construct, Span, Style};
use super::srt::{starts_srt_cue, unix_newlines, Lines};

const MAX_SRT_TAG_BYTES: usize = 512;

pub(super) fn push_text(spans: &mut Vec<Span>, text: &str) {
    if text.is_empty() {
        return;
    }
    match spans.last_mut() {
        Some(Span::Text(last)) => last.push_str(text),
        _ => spans.push(Span::Text(text.to_owned())),
    }
}

fn style_tag(tag: &str) -> Option<Span> {
    let inner = tag.strip_prefix('<')?.strip_suffix('>')?;
    match inner.strip_prefix('/') {
        Some(name) => Style::from_tag(name).map(Span::Close),
        None => Style::from_tag(inner).map(Span::Open),
    }
}

fn is_font_tag(tag: &str) -> bool {
    let lowered = tag.to_ascii_lowercase();
    let inner = lowered.trim_start_matches('<').trim_start_matches('/');
    inner.starts_with("font") && inner[4..].starts_with(|c: char| c == '>' || c.is_whitespace())
}

fn after_text_mark<'a>(text: &str, tail: &'a str) -> Option<&'a str> {
    let before = &text[..text.len() - tail.len()];
    if !before.is_empty() && !before.ends_with('\n') {
        return None;
    }
    let line = ["<i></i>", "<b></b>", "<u></u>"]
        .into_iter()
        .find_map(|mark| tail.strip_prefix(mark))?;
    starts_srt_cue(Lines::new(line).next()?).then_some(line)
}

pub(super) fn parse_srt_text(text: &str, captions: &mut Captions) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(['<', '{']) {
        push_text(&mut spans, &rest[..at]);
        let tail = &rest[at..];
        if let Some(line) = after_text_mark(text, tail) {
            rest = line;
            continue;
        }
        let close = if tail.starts_with('{') { '}' } else { '>' };
        let window = &tail.as_bytes()[..tail.len().min(MAX_SRT_TAG_BYTES)];
        let Some(end) = window
            .iter()
            .position(|byte| *byte == close as u8)
            .map(|end| end + 1)
        else {
            push_text(&mut spans, &tail[..1]);
            rest = &tail[1..];
            continue;
        };
        let tag = &tail[..end];
        if let Some(span) = (close == '>').then(|| style_tag(tag)).flatten() {
            if let Span::Open(style) = span {
                captions.count(style.construct());
            }
            spans.push(span);
        } else if close == '>' && is_font_tag(tag) {
            if !tag.starts_with("</") {
                captions.count(Construct::FontTag);
            }
        } else if close == '}' && tag.starts_with("{\\") {
            captions.count(Construct::PositionTag);
        } else {
            push_text(&mut spans, &tag[..1]);
            rest = &tail[1..];
            continue;
        }
        rest = &tail[end..];
    }
    push_text(&mut spans, rest);
    spans
}

fn entity(text: &str) -> Option<(char, usize)> {
    let (end, _) = text.char_indices().take(34).find(|(_, c)| *c == ';')?;
    let name = &text[1..end];
    let decoded = match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "lrm" => '\u{200E}',
        "rlm" => '\u{200F}',
        "nbsp" => '\u{00A0}',
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(code)?
        }
    };
    Some((decoded, end + 1))
}

fn vtt_tag(inner: &str, spans: &mut Vec<Span>, captions: &mut Captions) {
    if let Some(name) = inner.strip_prefix('/') {
        if let Some(style) = Style::from_tag(name.trim()) {
            spans.push(Span::Close(style));
        }
        return;
    }
    if inner.starts_with(|c: char| c.is_ascii_digit()) {
        captions.count(Construct::TimestampTag);
        return;
    }
    let head = inner
        .split(|c: char| c.is_whitespace())
        .next()
        .unwrap_or("");
    let (name, classes) = head.split_once('.').unwrap_or((head, ""));
    if let Some(style) = Style::from_tag(name) {
        captions.count(style.construct());
        if !classes.is_empty() {
            captions.count(Construct::StyleClass);
        }
        spans.push(Span::Open(style));
        return;
    }
    let construct = match name {
        "c" => Construct::ClassSpan,
        "v" => Construct::VoiceSpan,
        "lang" => Construct::LanguageSpan,
        "ruby" => Construct::Ruby,
        "rt" => return,
        _ => Construct::UnknownTag,
    };
    captions.count(construct);
}

pub(super) fn parse_vtt_text(text: &str, captions: &mut Captions) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(['<', '&']) {
        plain.push_str(&rest[..at]);
        let tail = &rest[at..];
        if let Some(after) = tail.strip_prefix('&') {
            match entity(tail) {
                Some((decoded, used)) => {
                    plain.push(decoded);
                    rest = &tail[used..];
                }
                None => {
                    plain.push('&');
                    rest = after;
                }
            }
            continue;
        }
        let after = &tail[1..];
        let inner = after
            .find(['<', '>'])
            .filter(|&end| after[end..].starts_with('>'))
            .map(|end| &after[..end])
            .filter(|inner| !inner.starts_with(char::is_whitespace));
        let Some(inner) = inner else {
            plain.push('<');
            rest = after;
            continue;
        };
        push_text(&mut spans, &unix_newlines(&std::mem::take(&mut plain)));
        vtt_tag(inner, &mut spans, captions);
        rest = &after[inner.len() + 1..];
    }
    plain.push_str(rest);
    push_text(&mut spans, &unix_newlines(&plain));
    spans
}

pub(super) fn nonempty_lines(text: &str) -> String {
    text.split('\n')
        .filter(|line| !line.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn write_srt_text(spans: &[Span]) -> String {
    let mut text = String::new();
    for span in spans {
        match span {
            Span::Text(plain) => text.push_str(plain),
            Span::Open(style) => text.push_str(&format!("<{}>", style.tag())),
            Span::Close(style) => text.push_str(&format!("</{}>", style.tag())),
        }
    }
    nonempty_lines(&text)
}

pub(super) fn write_vtt_text(spans: &[Span]) -> String {
    let mut text = String::new();
    for span in spans {
        match span {
            Span::Text(plain) => {
                for c in plain.chars() {
                    match c {
                        '&' => text.push_str("&amp;"),
                        '<' => text.push_str("&lt;"),
                        '>' => text.push_str("&gt;"),
                        other => text.push(other),
                    }
                }
            }
            Span::Open(style) => text.push_str(&format!("<{}>", style.tag())),
            Span::Close(style) => text.push_str(&format!("</{}>", style.tag())),
        }
    }
    nonempty_lines(&text)
}

pub(super) fn text_lines(spans: &[Span]) -> Vec<String> {
    let text: String = spans
        .iter()
        .filter_map(|span| match span {
            Span::Text(plain) => Some(plain.as_str()),
            _ => None,
        })
        .collect();
    text.split('\n')
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

pub(super) fn write_lrc_text(spans: &[Span]) -> String {
    text_lines(spans).join(" ")
}
