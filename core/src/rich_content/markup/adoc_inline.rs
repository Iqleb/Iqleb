use super::build::{code_style, plain, styled, Builder, Note};
use super::{window, MAX_INLINE_DEPTH};
use crate::rich_content::markdown::safe_link_target;
use crate::rich_content::{Link, Run, TextStyle};

pub(super) fn runs(text: &str, builder: &mut Builder) -> Vec<Run> {
    let mut out = Vec::new();
    inline(text, &TextStyle::default(), &None, 0, builder, &mut out);
    out
}

fn push(out: &mut Vec<Run>, text: &str, style: &TextStyle, link: &Option<Link>) {
    if !text.is_empty() {
        out.push(styled(text, style, link));
    }
}

fn boundary_before(text: &str, at: usize) -> bool {
    text[..at]
        .chars()
        .next_back()
        .is_none_or(|previous| !previous.is_alphanumeric())
}

fn bracket_end(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (at, character) in window(text).char_indices() {
        match character {
            '[' => depth += 1,
            ']' if depth == 0 => return Some(at),
            ']' => depth -= 1,
            _ => {}
        }
    }
    None
}

const MACRO_PREFIXES: [&str; 15] = [
    "http://",
    "https://",
    "link:",
    "mailto:",
    "image:",
    "xref:",
    "footnote:",
    "footnoteref:",
    "kbd:",
    "btn:",
    "menu:",
    "pass:",
    "stem:",
    "latexmath:",
    "asciimath:",
];

fn macro_start(rest: &str) -> bool {
    MACRO_PREFIXES.iter().any(|prefix| rest.starts_with(prefix))
}

fn macro_body<'a>(rest: &'a str, name: &str) -> Option<(&'a str, &'a str, usize)> {
    let after = rest.strip_prefix(name)?;
    let open = window(after).find('[')?;
    let target = &after[..open];
    if target.contains(char::is_whitespace) {
        return None;
    }
    let inner = &after[open + 1..];
    let close = bracket_end(inner)?;
    Some((target, &inner[..close], name.len() + open + 1 + close + 1))
}

fn constrained_close(rest: &str, marker: char) -> Option<usize> {
    let mut previous = marker;
    for (at, character) in window(rest).char_indices() {
        if character == marker
            && at > 0
            && !previous.is_whitespace()
            && rest[at + 1..]
                .chars()
                .next()
                .is_none_or(|next| !next.is_alphanumeric() && next != marker)
        {
            return Some(at);
        }
        previous = character;
    }
    None
}

fn inline(
    text: &str,
    style: &TextStyle,
    link: &Option<Link>,
    depth: usize,
    builder: &mut Builder,
    out: &mut Vec<Run>,
) {
    let mut start = 0;
    let mut at = 0;
    let mut counted = out.len();
    while at < text.len() {
        builder.spend_links(&out[counted..]);
        counted = out.len();
        if builder.exhausted() {
            break;
        }
        let rest = &text[at..];
        let character = rest.chars().next().unwrap_or(' ');
        if matches!(character, '`' | '*' | '_' | '+' | '<' | '{' | '[') || macro_start(rest) {
            builder.spend(window(rest).len());
        }
        let handled = match character {
            '\\' => escape(text, &mut start, at, out, style, link),
            '`' => code(rest, style, link, out, text, &mut start, at),
            '*' | '_' if depth < MAX_INLINE_DEPTH => emphasis(
                text, at, character, style, link, depth, builder, out, &mut start,
            ),
            '+' => passthrough(text, at, builder).map(|(skip, literal)| {
                push(out, &text[start..at], style, link);
                push(out, literal, style, link);
                start = at + skip;
                skip
            }),
            '<' => cross_reference(rest).map(|(skip, label)| {
                push(out, &text[start..at], style, link);
                push(out, label, style, link);
                start = at + skip;
                skip
            }),
            '{' => reference(rest).inspect(|_| builder.note(Note::ReferenceLiteral)),
            '[' => anchor(rest).inspect(|skip| {
                push(out, &text[start..at], style, link);
                start = at + skip;
            }),
            _ if boundary_before(text, at) && macro_start(rest) => {
                macro_or_url(text, at, style, link, depth, builder, out, &mut start)
            }
            _ => None,
        };
        at += handled.unwrap_or_else(|| character.len_utf8());
    }
    push(out, &text[start..], style, link);
    builder.spend_links(&out[counted..]);
}

fn escape(
    text: &str,
    start: &mut usize,
    at: usize,
    out: &mut Vec<Run>,
    style: &TextStyle,
    link: &Option<Link>,
) -> Option<usize> {
    let next = text[at + 1..].chars().next()?;
    if !matches!(
        next,
        '*' | '_' | '`' | '+' | '\\' | '[' | ']' | '{' | '<' | '#' | '^' | '~'
    ) {
        return None;
    }
    push(out, &text[*start..at], style, link);
    *start = at + 1;
    Some(1 + next.len_utf8())
}

fn code(
    rest: &str,
    style: &TextStyle,
    link: &Option<Link>,
    out: &mut Vec<Run>,
    text: &str,
    start: &mut usize,
    at: usize,
) -> Option<usize> {
    let (open, close) = if rest.starts_with("`+") {
        (2, "+`")
    } else if rest.starts_with("``") {
        (2, "``")
    } else {
        (1, "`")
    };
    let body = &rest[open..];
    let end = window(body).find(close).filter(|end| *end > 0)?;
    if close == "`" && body[..end].starts_with(char::is_whitespace) {
        return None;
    }
    push(out, &text[*start..at], style, link);
    let mut code = style.clone();
    code.name = code_style().name;
    out.push(styled(&body[..end], &code, link));
    *start = at + open + end + close.len();
    Some(open + end + close.len())
}

#[allow(clippy::too_many_arguments)]
fn emphasis(
    text: &str,
    at: usize,
    marker: char,
    style: &TextStyle,
    link: &Option<Link>,
    depth: usize,
    builder: &mut Builder,
    out: &mut Vec<Run>,
    start: &mut usize,
) -> Option<usize> {
    let rest = &text[at..];
    let doubled = rest.chars().nth(1) == Some(marker);
    let (open, end) = if doubled {
        let body = &rest[2..];
        let close = window(body)
            .find(&format!("{marker}{marker}"))
            .filter(|c| *c > 0)?;
        (2, close)
    } else {
        if !boundary_before(text, at) || rest[1..].chars().next().is_none_or(char::is_whitespace) {
            return None;
        }
        (1, constrained_close(&rest[1..], marker)?)
    };
    push(out, &text[*start..at], style, link);
    let mut inner = style.clone();
    if marker == '*' {
        inner.bold = true;
    } else {
        inner.italic = true;
    }
    let body = &rest[open..open + end];
    inline(body, &inner, link, depth + 1, builder, out);
    let skip = open + end + open;
    *start = at + skip;
    Some(skip)
}

fn passthrough<'a>(text: &'a str, at: usize, builder: &mut Builder) -> Option<(usize, &'a str)> {
    let rest = &text[at..];
    if let Some(body) = rest.strip_prefix("+++") {
        let end = window(body).find("+++")?;
        builder.note(Note::Raw);
        return Some((end + 6, ""));
    }
    if let Some(body) = rest.strip_prefix("++") {
        let end = window(body).find("++")?;
        return Some((end + 4, &body[..end]));
    }
    let body = rest.strip_prefix('+')?;
    if !boundary_before(text, at) || body.starts_with(char::is_whitespace) {
        return None;
    }
    let end = constrained_close(body, '+')?;
    Some((end + 2, &body[..end]))
}

pub(super) fn anchor(rest: &str) -> Option<usize> {
    let body = rest.strip_prefix("[[")?;
    let end = window(body).find("]]")?;
    let id = body[..end]
        .split_once(',')
        .map_or(&body[..end], |(id, _)| id);
    (id.starts_with(|c: char| c.is_alphabetic() || matches!(c, '_' | ':'))
        && id
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | ':' | '.' | '-')))
    .then_some(end + 4)
}

fn first_attribute(attributes: &str) -> &str {
    let quoted = attributes
        .strip_prefix('"')
        .and_then(|rest| rest.split_once('"'))
        .map(|(value, _)| value);
    quoted.unwrap_or_else(|| attributes.split(',').next().unwrap_or(""))
}

fn link_label(label: &str) -> &str {
    if label.contains('=') {
        first_attribute(label)
    } else {
        label.trim_matches('"')
    }
}

fn cross_reference(rest: &str) -> Option<(usize, &str)> {
    let body = rest.strip_prefix("<<")?;
    let end = window(body).find(">>")?;
    let inner = &body[..end];
    if !inner.starts_with(|c: char| {
        c.is_alphanumeric() || matches!(c, '_' | '#' | '/' | '.' | ':' | '{')
    }) || inner.contains('\n')
    {
        return None;
    }
    let label = inner
        .split_once(',')
        .map_or(inner, |(_, label)| label.trim());
    Some((end + 4, label))
}

fn reference(rest: &str) -> Option<usize> {
    let end = window(rest).find('}')?;
    let name = &rest[1..end];
    (!name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':')))
    .then_some(1)
}

fn target_link(target: &str, builder: &mut Builder) -> Option<Link> {
    if safe_link_target(target) {
        Some(Link {
            target: target.to_owned(),
            title: None,
        })
    } else {
        builder.note(Note::LinkUnsafe);
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn macro_or_url(
    text: &str,
    at: usize,
    style: &TextStyle,
    link: &Option<Link>,
    depth: usize,
    builder: &mut Builder,
    out: &mut Vec<Run>,
    start: &mut usize,
) -> Option<usize> {
    let rest = &text[at..];
    let mut emit = |label_runs: &mut dyn FnMut(&mut Builder, &mut Vec<Run>), skip: usize| {
        push(out, &text[*start..at], style, link);
        label_runs(builder, out);
        *start = at + skip;
        Some(skip)
    };
    if rest.starts_with("http://") || rest.starts_with("https://") {
        let end = window(rest)
            .find(|c: char| c.is_whitespace() || matches!(c, '[' | '<' | '>'))
            .unwrap_or(window(rest).len());
        let target = &rest[..end];
        if let Some(inner) = rest[end..].strip_prefix('[') {
            if let Some(close) = bracket_end(inner) {
                let label = link_label(&inner[..close]);
                let shown = if label.is_empty() { target } else { label };
                return emit(
                    &mut |builder, out| {
                        let resolved = target_link(target, builder);
                        inline(shown, style, &resolved, depth + 1, builder, out);
                    },
                    end + 1 + close + 1,
                );
            }
        }
        let target = target.trim_end_matches(['.', ',', ';', ':', '!', '?', ')']);
        return emit(
            &mut |builder, out| {
                let resolved = target_link(target, builder);
                out.push(styled(target, style, &resolved));
            },
            target.len(),
        );
    }
    for name in ["link:", "mailto:"] {
        if let Some((target, label, skip)) = macro_body(rest, name) {
            let url = if name == "mailto:" {
                format!("mailto:{target}")
            } else {
                target.to_owned()
            };
            let label = if name == "mailto:" {
                first_attribute(label)
            } else {
                link_label(label)
            };
            return emit(
                &mut |builder, out| {
                    let resolved = target_link(&url, builder);
                    let shown = if label.is_empty() { target } else { label };
                    out.push(styled(shown, style, &resolved));
                },
                skip,
            );
        }
    }
    if rest.starts_with("image::") {
        return None;
    }
    if let Some((_, label, skip)) = macro_body(rest, "image:") {
        let alt = first_attribute(label);
        return emit(
            &mut |builder, out| {
                builder.note(Note::Image);
                out.push(plain(&if alt.is_empty() {
                    "[image]".to_owned()
                } else {
                    format!("[image: {alt}]")
                }));
            },
            skip,
        );
    }
    for name in [
        "xref:",
        "footnote:",
        "footnoteref:",
        "kbd:",
        "btn:",
        "menu:",
    ] {
        if let Some((target, label, skip)) = macro_body(rest, name) {
            let shown = match name {
                "xref:" if label.is_empty() => target.to_owned(),
                "footnote:" | "footnoteref:" => format!("[{label}]"),
                "menu:" => format!("{target} > {label}"),
                _ => label.to_owned(),
            };
            return emit(&mut |_, out| out.push(styled(&shown, style, link)), skip);
        }
    }
    if let Some((_, _, skip)) = macro_body(rest, "pass:") {
        return emit(&mut |builder, _| builder.note(Note::Raw), skip);
    }
    for name in ["stem:", "latexmath:", "asciimath:"] {
        if let Some((_, label, skip)) = macro_body(rest, name) {
            return emit(
                &mut |builder, out| {
                    builder.note(Note::Math);
                    let mut code = style.clone();
                    code.name = code_style().name;
                    out.push(styled(label, &code, link));
                },
                skip,
            );
        }
    }
    None
}
