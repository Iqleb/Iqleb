use std::collections::{BTreeMap, BTreeSet};

use pulldown_cmark::{Event, Parser};

use crate::rich_content::html::{linear_math, runs_together};

const BLOCK_TAGS: &[&str] = &[
    "address",
    "article",
    "aside",
    "blockquote",
    "body",
    "caption",
    "center",
    "dd",
    "details",
    "dialog",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hr",
    "html",
    "li",
    "main",
    "nav",
    "ol",
    "p",
    "pre",
    "section",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "ul",
];

const HIDDEN_TAGS: &[&str] = &["head", "script", "style", "template"];

const MATH_TAGS: &[&str] = &[
    "math",
    "mfenced",
    "mfrac",
    "mlabeledtr",
    "mmultiscripts",
    "mover",
    "mroot",
    "msqrt",
    "msub",
    "msubsup",
    "msup",
    "mtable",
    "mtr",
    "munder",
    "munderover",
];

const RAW_TEXT_TAGS: &[&str] = &["script", "style"];

pub(super) fn is_block_tag(html: &str) -> bool {
    let name = html
        .strip_prefix('<')
        .map_or("", |rest| rest.strip_prefix('/').unwrap_or(rest));
    let end = name
        .find(|character: char| !character.is_ascii_alphanumeric())
        .unwrap_or(name.len());
    BLOCK_TAGS.contains(&name[..end].to_ascii_lowercase().as_str())
}

#[derive(Clone, Copy, Default)]
enum TagState {
    #[default]
    Name,
    Gap,
    Attribute,
    BeforeValue,
    Unquoted,
    Quoted(char),
}

impl TagState {
    fn next(self, character: char) -> Self {
        let space = character.is_ascii_whitespace();
        match (self, character) {
            (Self::Quoted(quote), _) if character == quote => Self::Gap,
            (Self::Quoted(_), _) => self,
            (Self::Name | Self::Gap, _) if space || character == '/' => Self::Gap,
            (Self::Name, _) => self,
            (Self::Gap, _) => Self::Attribute,
            (Self::Attribute, '/') => Self::Gap,
            (Self::Attribute, '=') => Self::BeforeValue,
            (Self::Attribute, _) => self,
            (Self::BeforeValue, _) if space => self,
            (Self::BeforeValue, '"' | '\'') => Self::Quoted(character),
            (Self::BeforeValue, _) => Self::Unquoted,
            (Self::Unquoted, _) if space => Self::Gap,
            (Self::Unquoted, _) => self,
        }
    }
}

#[derive(Default)]
struct TagScan {
    closing: bool,
    name: String,
    state: TagState,
    source: String,
}

struct Math {
    name: String,
    first: usize,
    open: BTreeMap<String, Vec<usize>>,
    layout: bool,
    markup: String,
    plain: String,
    raw: String,
}

pub(super) struct ClosedMath {
    pub(super) linear: Option<String>,
    first: usize,
    raw: String,
}

impl TagScan {
    fn is_empty(&self) -> bool {
        self.source.ends_with('/') && !matches!(self.state, TagState::Unquoted)
    }
}

#[derive(Default)]
pub(super) struct HtmlText {
    text: String,
    paragraphs: Vec<(String, bool)>,
    pre: bool,
    pre_lead: bool,
    tag: Option<TagScan>,
    until: Option<&'static str>,
    hidden: Option<String>,
    depth: usize,
    raw: Option<&'static str>,
    math: Option<Math>,
    closed: Option<ClosedMath>,
    openers: usize,
    skipped: BTreeSet<usize>,
    bare: bool,
    after_math: bool,
}

impl HtmlText {
    pub(super) fn feed(&mut self, mut rest: &str) {
        while !rest.is_empty() {
            rest = self.step(rest);
            if let Some(math) = self.closed.take() {
                if let Some(text) = &math.linear {
                    self.after_math = true;
                    self.append(text);
                    self.after_math = true;
                } else {
                    self.start_replay(&math);
                    self.feed(&math.raw);
                    self.end_replay();
                }
            }
        }
    }

    pub(super) fn feed_math_tag(&mut self, mut rest: &str) -> Option<ClosedMath> {
        while !rest.is_empty() {
            rest = self.step(rest);
        }
        self.closed.take()
    }

    fn step<'a>(&mut self, rest: &'a str) -> &'a str {
        let recording = self.in_math();
        let after = self.scan(rest);
        if recording {
            let read = &rest[..rest.len() - after.len()];
            if let Some(math) = &mut self.math {
                math.raw.push_str(read);
            } else if let Some(math) = &mut self.closed {
                math.raw.push_str(read);
            }
        }
        after
    }

    fn scan<'a>(&mut self, rest: &'a str) -> &'a str {
        if let Some(name) = self.raw {
            let Some(index) = raw_text_end(rest, name) else {
                return "";
            };
            self.raw = None;
            self.tag = Some(TagScan {
                closing: true,
                ..TagScan::default()
            });
            &rest[index + 2..]
        } else if let Some(terminator) = self.until {
            let Some(index) = rest.find(terminator) else {
                return "";
            };
            self.until = None;
            &rest[index + terminator.len()..]
        } else if self.tag.is_some() {
            self.scan_tag(rest)
        } else {
            let index = rest.find('<').unwrap_or(rest.len());
            self.push_text(&rest[..index]);
            if index == rest.len() {
                return "";
            }
            self.open_tag(&rest[index..])
        }
    }

    pub(super) fn finish(&mut self) {
        if let Some(raw) = self.skip_math() {
            self.feed(&raw);
        }
        self.reset_scan();
        self.boundary();
        self.pre = false;
    }

    pub(super) fn hidden(&self) -> bool {
        self.hidden.is_some()
    }

    pub(super) fn in_math(&self) -> bool {
        self.math.is_some()
    }

    pub(super) fn push_math_text(&mut self, text: &str) {
        if let Some(math) = self.math.as_mut().filter(|_| self.hidden.is_none()) {
            for character in text.chars() {
                match character {
                    '&' => math.markup.push_str("&amp;"),
                    '<' => math.markup.push_str("&lt;"),
                    _ => math.markup.push(character),
                }
            }
            math.plain.push_str(text);
        }
    }

    pub(super) fn skip_math(&mut self) -> Option<String> {
        let math = self.math.take()?;
        self.skipped = math.open.into_values().flatten().collect();
        self.openers = math.first + 1;
        self.reset_scan();
        Some(math.raw)
    }

    pub(super) fn start_replay(&mut self, math: &ClosedMath) {
        self.openers = math.first + 1;
        self.bare = true;
    }

    pub(super) fn end_replay(&mut self) {
        self.bare = false;
    }

    fn reset_scan(&mut self) {
        self.tag = None;
        self.until = None;
        self.hidden = None;
        self.depth = 0;
        self.raw = None;
    }

    pub(super) fn preformatted(&self) -> bool {
        self.pre
    }

    pub(super) fn take_paragraphs(&mut self) -> Vec<(String, bool)> {
        std::mem::take(&mut self.paragraphs)
    }

    fn push_text(&mut self, mut text: &str) {
        if self.pre_lead && !text.is_empty() {
            self.pre_lead = false;
            text = text.strip_prefix('\n').unwrap_or(text);
        }
        if self.hidden.is_none() {
            let mut decoded = String::new();
            decode_entities(text, &mut decoded);
            if self.in_math() {
                self.push_math_text(&decoded);
            } else {
                self.append(&decoded);
            }
        }
    }

    fn append(&mut self, text: &str) {
        if !text.is_empty() {
            if std::mem::take(&mut self.after_math) && runs_together(&self.text, text) {
                self.text.push(' ');
            }
            self.text.push_str(text);
        }
    }

    fn boundary(&mut self) {
        if self.pre {
            let text = std::mem::take(&mut self.text);
            let text = text.strip_suffix('\n').unwrap_or(&text);
            if !text.trim().is_empty() {
                self.paragraphs.push((text.to_owned(), true));
            }
            return;
        }
        let collapsed = self
            .text
            .split(|character: char| character.is_ascii_whitespace())
            .filter(|word| !word.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        self.text.clear();
        if !collapsed.is_empty() {
            self.paragraphs.push((collapsed, false));
        }
    }

    fn open_tag<'a>(&mut self, rest: &'a str) -> &'a str {
        self.pre_lead = false;
        if let Some(after) = rest.strip_prefix("<!--") {
            let empty = after.strip_prefix('>').or_else(|| after.strip_prefix("->"));
            if empty.is_none() {
                self.until = Some("-->");
            }
            return empty.unwrap_or(after);
        }
        if let Some(after) = rest.strip_prefix("<![CDATA[") {
            self.until = Some("]]>");
            return after;
        }
        if let Some(after) = rest.strip_prefix("<?") {
            self.until = Some("?>");
            return after;
        }
        let after = &rest[1..];
        let (closing, name_start) = match after.strip_prefix('/') {
            Some(name_start) => (true, name_start),
            None => (false, after),
        };
        if name_start.starts_with(|character: char| character.is_ascii_alphabetic()) {
            self.tag = Some(TagScan {
                closing,
                ..TagScan::default()
            });
            return name_start;
        }
        if after.starts_with('!') {
            self.until = Some(">");
            return after;
        }
        self.push_text("<");
        after
    }

    fn scan_tag<'a>(&mut self, rest: &'a str) -> &'a str {
        let Some(tag) = self.tag.as_mut() else {
            return rest;
        };
        for (index, character) in rest.char_indices() {
            if character == '>' && !matches!(tag.state, TagState::Quoted(_)) {
                tag.source.push_str(&rest[..index]);
                let finished = self.tag.take().unwrap_or_default();
                self.close_tag(&finished);
                return &rest[index + 1..];
            }
            if matches!(tag.state, TagState::Name)
                && !character.is_ascii_whitespace()
                && character != '/'
            {
                tag.name.push(character.to_ascii_lowercase());
            }
            tag.state = tag.state.next(character);
        }
        tag.source.push_str(rest);
        ""
    }

    fn close_tag(&mut self, tag: &TagScan) {
        let name = tag.name.as_str();
        let base = name.strip_prefix("mml:").unwrap_or(name);
        let is_math = MATH_TAGS.contains(&base);
        if !tag.closing {
            self.raw = RAW_TEXT_TAGS.iter().copied().find(|raw| *raw == name);
        }
        if let Some(hidden) = &self.hidden {
            if hidden == name {
                if !tag.closing {
                    self.depth += 1;
                } else if self.depth > 1 {
                    self.depth -= 1;
                } else {
                    self.hidden = None;
                    self.depth = 0;
                }
            }
        } else if !tag.closing && HIDDEN_TAGS.contains(&name) {
            if !self.pre && !self.in_math() {
                self.boundary();
            }
            self.hidden = Some(name.to_owned());
            self.depth = 1;
        } else if let Some(math) = &mut self.math {
            let slash = if tag.closing { "/" } else { "" };
            math.markup.push_str(&format!("<{slash}{}>", tag.source));
            math.plain.push(' ');
            if is_math && tag.closing {
                if let Some(open) = math.open.get_mut(name) {
                    open.pop();
                }
            } else if is_math && !tag.is_empty() {
                let open = math.open.entry(name.to_owned()).or_default();
                open.push(self.openers);
                self.openers += 1;
                math.layout |= base != "math";
            }
            if math.open[&math.name].is_empty() {
                self.closed = self.math.take().map(|math| ClosedMath {
                    linear: linear_math(&math.markup)
                        .unwrap_or_else(|| {
                            let words: Vec<_> = math.plain.split_ascii_whitespace().collect();
                            Some(words.join(" "))
                        })
                        .filter(|_| math.layout),
                    first: math.first,
                    raw: math.raw,
                });
            }
        } else if is_math && !tag.closing && !tag.is_empty() {
            let first = self.openers;
            self.openers += 1;
            if !self.skipped.contains(&first) && !(self.bare && base == "math") {
                let prefix = &name[..name.len() - base.len()];
                self.math = Some(Math {
                    name: name.to_owned(),
                    first,
                    open: BTreeMap::from([(name.to_owned(), vec![first])]),
                    layout: base != "math",
                    markup: format!("<{prefix}math><{}>", tag.source),
                    plain: String::new(),
                    raw: String::new(),
                });
            }
        } else if name == "pre" {
            if tag.closing == self.pre {
                self.boundary();
            }
            self.pre_lead = !tag.closing && !self.pre;
            self.pre = !tag.closing;
        } else if self.pre {
            if name == "br" {
                self.text.push('\n');
            }
        } else if BLOCK_TAGS.contains(&name) {
            self.boundary();
        } else if name == "br" {
            self.text.push(' ');
        }
    }
}

fn raw_text_end(text: &str, name: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let length = name.len() + 2;
    (0..bytes.len().saturating_sub(length)).find(|&index| {
        bytes[index] == b'<'
            && bytes[index + 1] == b'/'
            && bytes[index + 2..index + length].eq_ignore_ascii_case(name.as_bytes())
            && matches!(
                bytes[index + length],
                b'>' | b'/' | b' ' | b'\t' | b'\n' | b'\r' | b'\x0c'
            )
    })
}

fn decode_entities(text: &str, output: &mut String) {
    let mut rest = text;
    while let Some(index) = rest.find('&') {
        output.push_str(&rest[..index]);
        rest = &rest[index..];
        let decoded = rest.as_bytes()[1..]
            .iter()
            .take(33)
            .position(|byte| *byte == b';')
            .and_then(|end| entity(&rest[..end + 2]).map(|decoded| (decoded, end + 2)));
        match decoded {
            Some((decoded, length)) => {
                output.push_str(&decoded);
                rest = &rest[length..];
            }
            None => {
                output.push('&');
                rest = &rest[1..];
            }
        }
    }
    output.push_str(rest);
}

fn entity(reference: &str) -> Option<String> {
    let name = reference.strip_suffix(';')?.strip_prefix('&')?;
    if !name
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || character == '#')
    {
        return None;
    }
    let decoded = Parser::new(reference)
        .filter_map(|event| match event {
            Event::Text(text) => Some(text.into_string()),
            _ => None,
        })
        .collect::<String>();
    (decoded != reference).then_some(decoded)
}
