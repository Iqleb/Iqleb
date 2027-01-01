use std::collections::BTreeMap;

use super::build::{code_style, styled, Builder, Note};
use super::{window, MAX_INLINE_DEPTH};
use crate::rich_content::markdown::safe_link_target;
use crate::rich_content::{Link, Run, TextStyle};

pub(super) type Targets<'a> = BTreeMap<String, &'a str>;

pub(super) const ANONYMOUS: &str = "__";
pub(super) const DEFAULT_ROLE: &str = ".. default-role::";

const SCRIPT_ROLES: [&str; 4] = ["sup", "sub", "superscript", "subscript"];

pub(super) fn normalize_name(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub(super) fn runs(text: &str, targets: &Targets, builder: &mut Builder) -> Vec<Run> {
    let mut out = Vec::new();
    let mut inline = Inline {
        targets,
        builder,
        read_to: 0,
    };
    inline.scan(text, &TextStyle::default(), &None, 0, &mut out);
    out
}

struct Inline<'a, 'b> {
    targets: &'a Targets<'a>,
    builder: &'a mut Builder<'b>,
    read_to: usize,
}

fn push(out: &mut Vec<Run>, text: &str, style: &TextStyle, link: &Option<Link>) {
    if !text.is_empty() {
        out.push(styled(text, style, link));
    }
}

const ENCLOSING: [(char, char); 34] = [
    ('"', '"'),
    ('\'', '\''),
    ('(', ')'),
    ('<', '>'),
    ('[', ']'),
    ('{', '}'),
    ('‘', '’'),
    ('‘', '‚'),
    ('’', '’'),
    ('‚', '‘'),
    ('‚', '’'),
    ('“', '”'),
    ('“', '„'),
    ('”', '”'),
    ('„', '“'),
    ('„', '”'),
    ('«', '»'),
    ('»', '«'),
    ('»', '»'),
    ('‹', '›'),
    ('›', '‹'),
    ('›', '›'),
    ('⁅', '⁆'),
    ('⟨', '⟩'),
    ('〈', '〉'),
    ('《', '》'),
    ('「', '」'),
    ('『', '』'),
    ('【', '】'),
    ('〔', '〕'),
    ('（', '）'),
    ('［', '］'),
    ('｛', '｝'),
    ('｢', '｣'),
];

fn delimits(character: char) -> bool {
    matches!(
        character,
        '-' | '/'
            | ':'
            | '¡'
            | '§'
            | '¶'
            | '·'
            | '¿'
            | '־'
            | '،'
            | '؛'
            | '؟'
            | '।'
            | '\u{2010}'..='\u{2017}'
            | '\u{2020}'..='\u{2027}'
            | '\u{2030}'..='\u{2038}'
            | '、'
            | '。'
            | '・'
            | '！'
            | '，'
            | '．'
            | '：'
            | '；'
            | '？'
    )
}

fn start_boundary(text: &str, at: usize) -> bool {
    text[..at].chars().next_back().is_none_or(|previous| {
        !previous.is_alphanumeric()
            && (previous.is_whitespace()
                || delimits(previous)
                || ENCLOSING.iter().any(|(open, _)| *open == previous))
    })
}

fn end_boundary(text: &str, at: usize) -> bool {
    text[at..].chars().next().is_none_or(|next| {
        !next.is_alphanumeric()
            && (next.is_whitespace()
                || delimits(next)
                || matches!(next, '\\' | '.' | ',' | ';' | '!' | '?')
                || ENCLOSING.iter().any(|(_, close)| *close == next))
    })
}

fn opens(text: &str, at: usize, body: usize) -> bool {
    let next = text[body..].chars().next();
    let enclosed = text[..at]
        .chars()
        .next_back()
        .zip(next)
        .is_some_and(|pair| ENCLOSING.contains(&pair));
    start_boundary(text, at) && next.is_some_and(|c| !c.is_whitespace()) && !enclosed
}

fn escaped(text: &str, at: usize) -> bool {
    let backslashes = text[..at].bytes().rev().take_while(|b| *b == b'\\');
    backslashes.count() % 2 == 1
}

fn find_end(rest: &str, marker: &str, escapes: bool) -> Option<usize> {
    let rest = window(rest);
    let mut offset = rest.chars().next()?.len_utf8();
    while let Some(found) = rest[offset..].find(marker) {
        let at = offset + found;
        if !rest[..at].ends_with(char::is_whitespace)
            && !(escapes && escaped(rest, at))
            && end_boundary(rest, at + marker.len())
        {
            return Some(at);
        }
        offset = at + 1;
    }
    None
}

struct Closing<'a> {
    end: usize,
    underscores: usize,
    role: Option<&'a str>,
    used: usize,
}

fn find_tick(body: &str, prefixed: bool) -> Option<Closing<'_>> {
    let body = window(body);
    for (end, _) in body.match_indices('`') {
        let blank = body[..end]
            .chars()
            .next_back()
            .filter(|c| c.is_whitespace());
        if end == 0
            || escaped(body, end)
            || blank.is_some_and(|c| !escaped(body, end - c.len_utf8()))
        {
            continue;
        }
        let after = &body[end + 1..];
        let underscores = after.bytes().take_while(|b| *b == b'_').count();
        if !prefixed && matches!(underscores, 1 | 2) && end_boundary(after, underscores) {
            return Some(Closing {
                end,
                underscores,
                role: None,
                used: underscores,
            });
        }
        let role = after
            .strip_prefix(':')
            .filter(|_| !prefixed)
            .and_then(|tail| {
                let close = tail.find(|c| !is_role_character(c))?;
                (close > 0 && tail[close..].starts_with(':') && end_boundary(tail, close + 1))
                    .then_some(&tail[..close])
            });
        if role.is_some() || end_boundary(after, 0) {
            return Some(Closing {
                end,
                underscores: 0,
                role,
                used: role.map_or(0, |name| name.len() + 2),
            });
        }
    }
    None
}

fn is_role_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.' | '+')
}

fn name_length(text: &str) -> usize {
    let mut end = 0;
    loop {
        let tail = &text[end..];
        let word = tail
            .find(|c: char| !c.is_alphanumeric())
            .unwrap_or(tail.len());
        end += word;
        let joined = text[end..].starts_with(['-', '.', '_', '+', ':'])
            && text[end + 1..].starts_with(char::is_alphanumeric);
        if word == 0 || !joined {
            return end;
        }
        end += 1;
    }
}

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            out.push(character);
            continue;
        }
        match characters.next() {
            Some(next) if next.is_whitespace() => {}
            next => out.push(next.unwrap_or(character)),
        }
    }
    out
}

impl Inline<'_, '_> {
    fn link_for(&mut self, target: &str) -> Option<Link> {
        if safe_link_target(target) {
            Some(Link {
                target: target.to_owned(),
                title: None,
            })
        } else {
            self.builder.note(Note::LinkUnsafe);
            None
        }
    }

    fn resolve(&mut self, name: &str) -> Option<Link> {
        let url = self.targets.get(name).filter(|url| !url.is_empty())?;
        self.link_for(url)
    }

    fn scan(
        &mut self,
        text: &str,
        style: &TextStyle,
        link: &Option<Link>,
        depth: usize,
        out: &mut Vec<Run>,
    ) {
        let outer = std::mem::take(&mut self.read_to);
        let mut start = 0;
        let mut at = 0;
        let mut counted = out.len();
        while at < text.len() {
            self.builder.spend_links(&out[counted..]);
            counted = out.len();
            if self.builder.exhausted() {
                break;
            }
            let rest = &text[at..];
            let character = rest.chars().next().unwrap_or(' ');
            if matches!(character, '`' | '*' | ':' | 'h') || character.is_alphanumeric() {
                self.builder.spend(window(rest).len().min(64));
            }
            if matches!(character, '`' | '*') || rest.starts_with("_`") {
                self.builder.spend(window(rest).len());
            }
            let skip = match character {
                '\\' => self.escape(text, at, style, link, out, &mut start),
                '`' if rest.starts_with("``") => {
                    self.literal(text, at, style, link, out, &mut start)
                }
                '`' => self.reference(text, at, at, None, style, link, out, &mut start),
                ':' if start_boundary(text, at) => {
                    self.role(text, at, style, link, out, &mut start)
                }
                '*' if depth < MAX_INLINE_DEPTH => {
                    self.emphasis(text, at, style, link, depth, out, &mut start)
                }
                '_' if rest.starts_with("_`") => {
                    self.inline_target(text, at, style, link, out, &mut start)
                }
                '[' if start_boundary(text, at) => {
                    self.note_reference(text, at, style, link, out, &mut start)
                }
                'h' if start_boundary(text, at) => self
                    .url(text, at, style, link, out, &mut start)
                    .or_else(|| self.simple_reference(text, at, style, link, out, &mut start)),
                _ if character.is_alphanumeric() && start_boundary(text, at) => {
                    self.simple_reference(text, at, style, link, out, &mut start)
                }
                _ => None,
            };
            at += skip.unwrap_or_else(|| {
                if character.is_alphanumeric() && start_boundary(text, at) {
                    rest.find(|c: char| !c.is_alphanumeric())
                        .unwrap_or(rest.len())
                        .max(character.len_utf8())
                } else {
                    character.len_utf8()
                }
            });
        }
        push(out, &text[start..], style, link);
        self.builder.spend_links(&out[counted..]);
        self.read_to = outer;
    }

    fn escape(
        &mut self,
        text: &str,
        at: usize,
        style: &TextStyle,
        link: &Option<Link>,
        out: &mut Vec<Run>,
        start: &mut usize,
    ) -> Option<usize> {
        let next = text[at + 1..].chars().next()?;
        push(out, &text[*start..at], style, link);
        *start = at + 1;
        if next.is_whitespace() {
            *start = at + 1 + next.len_utf8();
        }
        Some(1 + next.len_utf8())
    }

    fn literal(
        &mut self,
        text: &str,
        at: usize,
        style: &TextStyle,
        link: &Option<Link>,
        out: &mut Vec<Run>,
        start: &mut usize,
    ) -> Option<usize> {
        let body = &text[at + 2..];
        if !opens(text, at, at + 2) {
            return None;
        }
        let end = find_end(body, "``", false)?;
        push(out, &text[*start..at], style, link);
        let mut code = style.clone();
        code.name = code_style().name;
        out.push(styled(&body[..end], &code, link));
        *start = at + end + 4;
        Some(end + 4)
    }

    #[allow(clippy::too_many_arguments)]
    fn emphasis(
        &mut self,
        text: &str,
        at: usize,
        style: &TextStyle,
        link: &Option<Link>,
        depth: usize,
        out: &mut Vec<Run>,
        start: &mut usize,
    ) -> Option<usize> {
        let rest = &text[at..];
        let strong = rest.starts_with("**");
        let open = if strong { 2 } else { 1 };
        let marker = if strong { "**" } else { "*" };
        let body = &rest[open..];
        if !opens(text, at, at + open) {
            return None;
        }
        let end = find_end(body, marker, true)?;
        push(out, &text[*start..at], style, link);
        let mut inner = style.clone();
        if strong {
            inner.bold = true;
        } else {
            inner.italic = true;
        }
        self.scan(&body[..end], &inner, link, depth + 1, out);
        let skip = open + end + marker.len();
        *start = at + skip;
        Some(skip)
    }

    fn role(
        &mut self,
        text: &str,
        at: usize,
        style: &TextStyle,
        link: &Option<Link>,
        out: &mut Vec<Run>,
        start: &mut usize,
    ) -> Option<usize> {
        let rest = &text[at + 1..];
        let end = rest.find(':')?;
        let role = &rest[..end];
        if role.is_empty()
            || !role.chars().all(is_role_character)
            || !rest[end + 1..].starts_with('`')
        {
            return None;
        }
        self.reference(text, at, at + end + 2, Some(role), style, link, out, start)
    }

    #[allow(clippy::too_many_arguments)]
    fn reference(
        &mut self,
        text: &str,
        from: usize,
        tick: usize,
        prefix_role: Option<&str>,
        style: &TextStyle,
        link: &Option<Link>,
        out: &mut Vec<Run>,
        start: &mut usize,
    ) -> Option<usize> {
        let body = &text[tick + 1..];
        if body.starts_with(|c: char| c == '`' || c.is_whitespace())
            || (prefix_role.is_none() && !opens(text, from, tick + 1))
        {
            return None;
        }
        let closing = find_tick(body, prefix_role.is_some())?;
        let end = closing.end;
        let content = &body[..end];
        let hyperlink = closing.underscores > 0;
        let role = prefix_role.or(closing.role);
        let (label, target) = split_embedded(content);
        push(out, &text[*start..from], style, link);
        if hyperlink {
            let resolved = match target {
                Some(target) => match alias_of(target) {
                    Some(alias) => self.resolve(&normalize_name(alias)),
                    None => self.link_for(&unescape(target)),
                },
                None => self.resolve(&normalize_name(content)),
            };
            push(
                out,
                &unescape(label),
                style,
                &resolved.or_else(|| link.clone()),
            );
        } else {
            let numbered = role.and_then(|name| numbered_document(name, content));
            match role {
                _ if numbered.is_some() => {
                    let (label, url) = numbered.unwrap_or_default();
                    let link = self.link_for(&url);
                    push(out, &label, style, &link);
                }
                Some("math") => {
                    self.builder.note(Note::Math);
                    let mut code = style.clone();
                    code.name = code_style().name;
                    out.push(styled(content, &code, link));
                }
                Some(name)
                    if SCRIPT_ROLES
                        .iter()
                        .any(|role| name.eq_ignore_ascii_case(role)) =>
                {
                    self.builder.note(Note::ScriptFormatting);
                    push(out, content, style, link);
                }
                Some("strong") => {
                    let mut inner = style.clone();
                    inner.bold = true;
                    push(out, &unescape(label), &inner, link);
                }
                Some("emphasis" | "title" | "title-reference" | "t") | None => {
                    let raw = role.is_none() && self.targets.contains_key(DEFAULT_ROLE);
                    let mut inner = style.clone();
                    inner.italic |= role.is_none_or(|name| name == "emphasis");
                    let label = if raw {
                        label.to_owned()
                    } else {
                        unescape(label)
                    };
                    push(out, &label, &inner, link);
                }
                Some("code") => push(out, content, style, link),
                Some(_) => push(out, label, style, link),
            }
        }
        let total = tick + 1 + end + 1 + closing.used - from;
        *start = from + total;
        Some(total)
    }

    fn url(
        &mut self,
        text: &str,
        at: usize,
        style: &TextStyle,
        link: &Option<Link>,
        out: &mut Vec<Run>,
        start: &mut usize,
    ) -> Option<usize> {
        let rest = &text[at..];
        if !(rest.starts_with("http://") || rest.starts_with("https://")) {
            return None;
        }
        let end = window(rest)
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>'))
            .unwrap_or(window(rest).len());
        let url = rest[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', ')', '`']);
        push(out, &text[*start..at], style, link);
        let resolved = self.link_for(url);
        out.push(styled(url, style, &resolved));
        *start = at + url.len();
        Some(url.len())
    }

    fn simple_reference(
        &mut self,
        text: &str,
        at: usize,
        style: &TextStyle,
        link: &Option<Link>,
        out: &mut Vec<Run>,
        start: &mut usize,
    ) -> Option<usize> {
        if at < self.read_to {
            return None;
        }
        let rest = window(&text[at..]);
        let length = name_length(rest);
        self.builder.spend(length);
        self.read_to = at + length;
        let name = &rest[..length];
        let tail = &rest[length..];
        let underscores = tail.bytes().take_while(|b| *b == b'_').count();
        let key = match underscores {
            1 => normalize_name(name),
            2 => ANONYMOUS.to_owned(),
            _ => return None,
        };
        if !end_boundary(tail, underscores) || !self.targets.contains_key(&key) {
            return None;
        }
        push(out, &text[*start..at], style, link);
        let resolved = self.resolve(&key).or_else(|| link.clone());
        push(out, name, style, &resolved);
        *start = at + length + underscores;
        Some(length + underscores)
    }

    fn inline_target(
        &mut self,
        text: &str,
        at: usize,
        style: &TextStyle,
        link: &Option<Link>,
        out: &mut Vec<Run>,
        start: &mut usize,
    ) -> Option<usize> {
        if !opens(text, at, at + 2) {
            return None;
        }
        let body = &text[at + 2..];
        let end = find_end(body, "`", true)?;
        push(out, &text[*start..at], style, link);
        push(out, &unescape(&body[..end]), style, link);
        *start = at + end + 3;
        Some(end + 3)
    }

    fn note_reference(
        &mut self,
        text: &str,
        at: usize,
        style: &TextStyle,
        link: &Option<Link>,
        out: &mut Vec<Run>,
        start: &mut usize,
    ) -> Option<usize> {
        let rest = window(&text[at..]);
        let close = 1 + rest[1..].find(|c: char| {
            !(c.is_alphanumeric() || matches!(c, '-' | '.' | '_' | '+' | ':' | '#' | '*'))
        })?;
        let label = rest.get(..=close)?;
        if !rest[close..].starts_with("]_")
            || !end_boundary(rest, close + 2)
            || !self.targets.contains_key(&normalize_name(label))
        {
            return None;
        }
        push(out, &text[*start..=at + close], style, link);
        *start = at + close + 2;
        Some(close + 2)
    }
}

fn alias_of(target: &str) -> Option<&str> {
    target
        .strip_suffix('_')
        .filter(|name| !name.contains("://") && !escaped(target, name.len()))
}

fn split_embedded(content: &str) -> (&str, Option<&str>) {
    match content.strip_suffix('>').and_then(|head| head.rfind('<')) {
        Some(open)
            if (open == 0 || content[..open].ends_with(' '))
                && content[open + 1..].trim_start().len() == content.len() - open - 1
                && !content[..content.len() - 1].ends_with(char::is_whitespace) =>
        {
            let label = content[..open].trim_end();
            let target = &content[open + 1..content.len() - 1];
            (
                if label.is_empty() {
                    alias_of(target).unwrap_or(target)
                } else {
                    label
                },
                Some(target),
            )
        }
        _ => (content, None),
    }
}

fn numbered_document(role: &str, content: &str) -> Option<(String, String)> {
    let (written, section) = content.split_at(content.find('#').unwrap_or(content.len()));
    let number: u32 = written.parse().ok()?;
    match role.to_ascii_lowercase().as_str() {
        "pep" | "pep-reference" if number <= 9999 => Some((
            format!("PEP {written}"),
            format!("https://peps.python.org/pep-{number:04}{section}"),
        )),
        "rfc" | "rfc-reference" if number > 0 => Some((
            format!("RFC {number}"),
            format!("https://tools.ietf.org/html/rfc{number}.html{section}"),
        )),
        _ => None,
    }
}
