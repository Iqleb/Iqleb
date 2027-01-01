use super::error::CaptionError;
use super::model::{Captions, Construct, Span, Style};

pub const MAX_OVERRIDE_BLOCK_BYTES: usize = 4096;

const BACKSLASH_END: char = '\u{2060}';

const STYLES: [Style; 3] = [Style::Italic, Style::Bold, Style::Underline];

const TAGS: &[(&str, Construct)] = &[
    ("fscx", Construct::FontOverride),
    ("fscy", Construct::FontOverride),
    ("xbord", Construct::FontOverride),
    ("ybord", Construct::FontOverride),
    ("xshad", Construct::FontOverride),
    ("yshad", Construct::FontOverride),
    ("alpha", Construct::Colour),
    ("iclip", Construct::PositionTag),
    ("move", Construct::PositionTag),
    ("fade", Construct::Fade),
    ("bord", Construct::FontOverride),
    ("blur", Construct::FontOverride),
    ("shad", Construct::FontOverride),
    ("clip", Construct::PositionTag),
    ("fsp", Construct::FontOverride),
    ("fad", Construct::Fade),
    ("frx", Construct::FontOverride),
    ("fry", Construct::FontOverride),
    ("frz", Construct::FontOverride),
    ("fax", Construct::FontOverride),
    ("fay", Construct::FontOverride),
    ("pos", Construct::PositionTag),
    ("org", Construct::PositionTag),
    ("pbo", Construct::Drawing),
    ("kf", Construct::Karaoke),
    ("ko", Construct::Karaoke),
    ("kt", Construct::Karaoke),
    ("fs", Construct::FontOverride),
    ("fn", Construct::FontOverride),
    ("fr", Construct::FontOverride),
    ("fe", Construct::FontOverride),
    ("be", Construct::FontOverride),
    ("an", Construct::PositionTag),
    ("1c", Construct::Colour),
    ("2c", Construct::Colour),
    ("3c", Construct::Colour),
    ("4c", Construct::Colour),
    ("1a", Construct::Colour),
    ("2a", Construct::Colour),
    ("3a", Construct::Colour),
    ("4a", Construct::Colour),
    ("k", Construct::Karaoke),
    ("K", Construct::Karaoke),
    ("c", Construct::Colour),
];

const SHORT_TAGS: &[(&str, Construct)] = &[
    ("a", Construct::PositionTag),
    ("q", Construct::PositionTag),
    ("s", Construct::FontOverride),
    ("t", Construct::Fade),
];

fn is_bidi_mark(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

fn push_text(spans: &mut Vec<Span>, text: &str) {
    if text.is_empty() {
        return;
    }
    match spans.last_mut() {
        Some(Span::Text(last)) => last.push_str(text),
        _ => spans.push(Span::Text(text.to_owned())),
    }
}

fn tag_segments(block: &str) -> Vec<&str> {
    let mut segments = Vec::new();
    let mut depth = 0usize;
    let mut from = 0;
    for (at, c) in block.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            '\\' if depth == 0 => {
                segments.push(&block[from..at]);
                from = at + 1;
            }
            _ => {}
        }
    }
    segments.push(&block[from..]);
    segments
}

fn argument_follows(argument: &str) -> bool {
    argument.is_empty()
        || argument.starts_with(|c: char| {
            c.is_ascii_digit() || matches!(c, '-' | '+' | '(' | '&' | '.' | ' ')
        })
}

const MIN_BOLD_WEIGHT: u64 = 600;

struct Line<'a> {
    spans: Vec<Span>,
    open: [bool; 3],
    drawing: bool,
    captions: &'a mut Captions,
}

impl Line<'_> {
    fn set(&mut self, style: Style, on: bool) {
        let at = STYLES.iter().position(|known| *known == style).unwrap_or(0);
        if self.open[at] == on {
            return;
        }
        self.open[at] = on;
        if on {
            self.captions.count(style.construct());
            self.spans.push(Span::Open(style));
        } else {
            self.spans.push(Span::Close(style));
        }
    }

    fn reset(&mut self) {
        for style in STYLES.into_iter().rev() {
            self.set(style, false);
        }
    }

    fn tag(&mut self, segment: &str) {
        if segment.is_empty() {
            return;
        }
        let toggled = match segment.as_bytes()[0] {
            b'i' => Some(Style::Italic),
            b'b' => Some(Style::Bold),
            b'u' => Some(Style::Underline),
            _ => None,
        };
        if let Some(style) = toggled {
            let argument = &segment[1..];
            if argument.bytes().all(|byte| byte.is_ascii_digit()) {
                if argument.is_empty() {
                    self.captions.count(Construct::FontOverride);
                }
                let on = match (style, argument.parse::<u64>()) {
                    (Style::Bold, Ok(weight)) => weight == 1 || weight >= MIN_BOLD_WEIGHT,
                    _ => argument.bytes().any(|byte| byte != b'0'),
                };
                self.set(style, on);
                return;
            }
        }
        if segment.starts_with('r') {
            self.captions.count(Construct::FontOverride);
            self.reset();
            return;
        }
        if let Some(argument) = segment.strip_prefix('p') {
            if !argument.is_empty() && argument.bytes().all(|byte| byte.is_ascii_digit()) {
                let drawing = argument.bytes().any(|byte| byte != b'0');
                if drawing && !self.drawing {
                    self.captions.count(Construct::Drawing);
                }
                self.drawing = drawing;
                return;
            }
        }
        let known = TAGS
            .iter()
            .chain(SHORT_TAGS)
            .find(|(name, _)| {
                segment
                    .strip_prefix(name)
                    .is_some_and(|argument| *name == "fn" || argument_follows(argument))
            })
            .map(|(_, construct)| *construct);
        self.captions.count(known.unwrap_or(Construct::UnknownTag));
    }

    fn block(&mut self, inner: &str) {
        if !inner.contains('\\') {
            self.captions.count(Construct::InlineComment);
        }
        let marks: String = inner.chars().filter(|c| is_bidi_mark(*c)).collect();
        let tags: String = inner.chars().filter(|c| !is_bidi_mark(*c)).collect();
        for segment in tag_segments(&tags).into_iter().skip(1) {
            self.tag(segment);
        }
        if !self.drawing {
            push_text(&mut self.spans, &marks);
        }
    }

    fn text(&mut self, text: &str) {
        if self.drawing {
            return;
        }
        let mut plain = String::new();
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            if c != '\\' {
                plain.push(c);
                continue;
            }
            match chars.peek() {
                Some('N' | 'n') => plain.push('\n'),
                Some('h') => plain.push('\u{A0}'),
                Some('{') => plain.push('{'),
                Some('}') => plain.push('}'),
                Some(&BACKSLASH_END) => plain.push('\\'),
                _ => {
                    plain.push('\\');
                    continue;
                }
            }
            chars.next();
        }
        push_text(&mut self.spans, &plain);
    }
}

pub(super) fn parse_ass_text(
    text: &str,
    line: usize,
    captions: &mut Captions,
) -> Result<Vec<Span>, CaptionError> {
    let mut state = Line {
        spans: Vec::new(),
        open: [false; 3],
        drawing: false,
        captions,
    };
    let last_close = text.rfind('}');
    let mut rest = text;
    while let Some(at) = rest.find('{') {
        let escaped = rest[..at].ends_with('\\');
        let tail = &rest[at..];
        let closes = last_close.is_some_and(|last| last >= text.len() - tail.len());
        if escaped || !closes {
            state.text(&rest[..at + 1]);
            rest = &tail[1..];
            continue;
        }
        state.text(&rest[..at]);
        let window = &tail.as_bytes()[1..tail.len().min(MAX_OVERRIDE_BLOCK_BYTES + 2)];
        let end =
            window
                .iter()
                .position(|byte| *byte == b'}')
                .ok_or(CaptionError::OverrideTooLong {
                    line,
                    limit: MAX_OVERRIDE_BLOCK_BYTES,
                })?;
        state.block(&tail[1..1 + end]);
        rest = &tail[end + 2..];
    }
    state.text(rest);
    state.reset();
    Ok(state.spans)
}

fn push_literal(text: &mut String, plain: &str) {
    for c in plain.chars() {
        match c {
            '\r' => {}
            '{' => text.push_str("\\{"),
            _ => {
                if text.ends_with('\\') && matches!(c, 'N' | 'n' | 'h' | '}' | BACKSLASH_END) {
                    text.push(BACKSLASH_END);
                }
                text.push(c);
            }
        }
    }
}

fn push_tag(text: &mut String, style: Style, on: u8) {
    if text.ends_with('\\') {
        text.push(BACKSLASH_END);
    }
    text.push_str(&format!("{{\\{}{on}}}", style.tag()));
}

pub(super) fn write_ass_text(spans: &[Span]) -> String {
    let mut text = String::new();
    for span in spans {
        match span {
            Span::Text(plain) => push_literal(&mut text, plain),
            Span::Open(style) => push_tag(&mut text, *style, 1),
            Span::Close(style) => push_tag(&mut text, *style, 0),
        }
    }
    text
}
