use super::adoc_inline;
use super::build::{plain, Builder, Note};
use super::{quoted_remainder, MarkupReadError};
use crate::rich_content::odt::format_number;
use crate::rich_content::{Diagnostic, Document, DocumentBlock};

type Outcome = Result<(), MarkupReadError>;

const ADMONITIONS: [(&str, &str); 5] = [
    ("NOTE", "Note:"),
    ("TIP", "Tip:"),
    ("IMPORTANT", "Important:"),
    ("WARNING", "Warning:"),
    ("CAUTION", "Caution:"),
];

const DIAGRAM_LANGUAGES: [&str; 12] = [
    "plantuml",
    "mermaid",
    "ditaa",
    "graphviz",
    "dot",
    "blockdiag",
    "seqdiag",
    "svgbob",
    "vega",
    "vegalite",
    "nomnoml",
    "wavedrom",
];

const MATH_STYLES: [&str; 3] = ["stem", "latexmath", "asciimath"];

const NAMED_ATTRIBUTES: [&str; 20] = [
    "align",
    "attribution",
    "caption",
    "citetitle",
    "cols",
    "format",
    "frame",
    "grid",
    "id",
    "indent",
    "language",
    "options",
    "opts",
    "reftext",
    "role",
    "separator",
    "start",
    "subs",
    "title",
    "width",
];

const DOT_FORMATS: [&str; 5] = ["1", "a", "i", "A", "I"];

const ATTRIBUTE_LINE_LOOKAHEAD: usize = 8;

const QUOTE_STYLES: [&str; 2] = ["quote", "verse"];

const PARAGRAPH_STYLES: [&str; 11] = [
    "source",
    "listing",
    "literal",
    "abstract",
    "partintro",
    "example",
    "sidebar",
    "normal",
    "open",
    "pass",
    "comment",
];

pub(super) fn parse(
    text: &str,
    dropped: Vec<Diagnostic>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Document, MarkupReadError> {
    let lines: Vec<&str> = text.split('\n').map(str::trim_end).collect();
    let mut parser = Parser {
        lines: &lines,
        pos: 0,
        builder: Builder::new(cancelled),
        attrs: Attrs::default(),
        lists: Vec::new(),
        after_blank: false,
    };
    parser.header()?;
    parser.blocks(None, 0)?;
    parser.builder.finish(dropped)
}

#[derive(Default)]
struct Attrs {
    style: String,
    positional: Vec<String>,
    attribution: Option<String>,
    citetitle: Option<String>,
    header: bool,
    columns: Option<usize>,
    format: String,
    separator: Option<char>,
    named: bool,
    start: Option<u32>,
    after_blank: bool,
}

impl Attrs {
    fn followed_by(mut self, inner: &str) -> Self {
        let mut parts = Vec::new();
        let mut current = String::new();
        let mut quoted = false;
        for character in inner.chars() {
            match character {
                '"' => quoted = !quoted,
                ',' if !quoted => parts.push(std::mem::take(&mut current)),
                _ => current.push(character),
            }
        }
        parts.push(current);
        let mut position = 0;
        for (index, part) in parts.iter().enumerate() {
            let part = part.trim();
            let named = part
                .split_once('=')
                .map(|(name, value)| (name.trim_end(), value.trim_start()))
                .filter(|(name, _)| is_attribute_name(name));
            self.named |= named.is_some_and(|(name, _)| NAMED_ATTRIBUTES.contains(&name));
            if index == 0 && named.is_some() {
                if self.positional.is_empty() {
                    self.positional.push(String::new());
                }
                position = 1;
            }
            match named {
                Some(("cols", value)) => {
                    self.columns = value.parse().ok().or_else(|| {
                        value
                            .split([',', ';'])
                            .map(|item| {
                                item.split_once('*')
                                    .and_then(|(count, _)| count.trim().parse::<usize>().ok())
                                    .unwrap_or(1)
                            })
                            .try_fold(0, usize::checked_add)
                    })
                }
                Some(("attribution", value)) => self.attribution = Some(value.to_owned()),
                Some(("citetitle", value)) => self.citetitle = Some(value.to_owned()),
                Some(("start", value)) => self.start = value.parse().ok().or(self.start),
                Some(("format", value)) => self.format = value.to_owned(),
                Some(("separator", value)) => {
                    self.separator = if value == "\\t" {
                        Some('\t')
                    } else {
                        value.chars().next()
                    }
                }
                Some(("options" | "opts", value)) => {
                    self.header |= value.split(',').any(|option| option.trim() == "header")
                }
                Some(_) => {}
                None => {
                    if index == 0 {
                        self.header |= part.contains("%header");
                        let style = part.split(['#', '.', '%']).next().unwrap_or("");
                        if !style.is_empty() {
                            self.style = style.to_ascii_lowercase();
                        }
                    }
                    match self.positional.get_mut(position) {
                        Some(earlier) if !part.is_empty() => *earlier = part.to_owned(),
                        Some(_) => {}
                        None => self.positional.push(part.to_owned()),
                    }
                    position += 1;
                }
            }
        }
        self
    }

    fn language(&self) -> &str {
        self.positional.get(1).map_or("", String::as_str)
    }

    fn list_format(&self, dots: usize) -> &'static str {
        match self.style.as_str() {
            "arabic" => "1",
            "loweralpha" => "a",
            "lowerroman" => "i",
            "upperalpha" => "A",
            "upperroman" => "I",
            _ => DOT_FORMATS[dots - 1],
        }
    }
}

struct Parser<'a> {
    lines: &'a [&'a str],
    pos: usize,
    builder: Builder<'a>,
    attrs: Attrs,
    lists: Vec<OpenList<'a>>,
    after_blank: bool,
}

struct OpenList<'a> {
    marker: &'a str,
    next: u32,
    format: &'static str,
}

fn is_comment_delimiter(line: &str) -> bool {
    line.len() >= 4 && line.bytes().all(|byte| byte == b'/')
}

fn is_attribute_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

fn is_attribute_entry(line: &str) -> bool {
    let Some(rest) = line.strip_prefix(':') else {
        return false;
    };
    let Some(end) = rest.find(':') else {
        return false;
    };
    is_attribute_name(rest[..end].trim_matches('!'))
        && rest[end + 1..]
            .chars()
            .next()
            .is_none_or(char::is_whitespace)
}

fn is_conditional(line: &str) -> bool {
    ["ifdef::", "ifndef::", "ifeval::", "endif::"]
        .iter()
        .any(|prefix| line.starts_with(prefix))
        && line.ends_with(']')
}

fn delimiter_kind(line: &str) -> Option<char> {
    let first = line.chars().next()?;
    if matches!(first, '-' | '.' | '=' | '_' | '*' | '+')
        && line.len() >= 4
        && line.chars().all(|c| c == first)
    {
        return Some(first);
    }
    if line == "--" {
        return Some('o');
    }
    if line.starts_with("```") {
        return Some('`');
    }
    if matches!(first, '|' | ',' | ':' | '!')
        && line.len() >= 4
        && line[1..].bytes().all(|byte| byte == b'=')
    {
        return Some(first);
    }
    None
}

fn is_attribute_line(line: &str) -> bool {
    line.strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .is_some_and(|inner| {
            inner.chars().next().is_none_or(|c| {
                c.is_alphabetic() || matches!(c, '_' | '.' | '#' | '%' | '{' | ',' | '"' | '\'')
            })
        })
}

fn styles_a_paragraph(line: &str) -> bool {
    let inner = &line[1..line.len() - 1];
    let attrs = Attrs::default().followed_by(inner);
    let style = attrs.style.as_str();
    inner.starts_with(['.', '#', '%'])
        || attrs.named
        || PARAGRAPH_STYLES.contains(&style)
        || DIAGRAM_LANGUAGES.contains(&style)
        || QUOTE_STYLES.contains(&style)
        || MATH_STYLES.contains(&style)
        || ADMONITIONS
            .iter()
            .any(|(name, _)| style.eq_ignore_ascii_case(name))
}

fn starts_styled_block(line: &str) -> bool {
    is_attribute_line(line)
        || is_block_title(line)
        || is_block_anchor(line)
        || is_comment_delimiter(line)
        || delimiter_kind(line).is_some()
        || is_block_macro(line).is_some()
        || heading_level(line).is_some()
        || list_marker(line).is_some()
}

fn is_block_title(line: &str) -> bool {
    line.strip_prefix('.')
        .and_then(|rest| rest.chars().next())
        .is_some_and(|c| c != '.' && !c.is_whitespace())
}

fn is_block_anchor(line: &str) -> bool {
    line.strip_prefix("[[")
        .and_then(|rest| rest.strip_suffix("]]"))
        .is_some_and(|id| id.starts_with(|c: char| c.is_alphabetic() || c == '_'))
}

fn introduces_block(line: &str) -> bool {
    is_attribute_line(line)
        || is_block_title(line)
        || is_comment_line(line)
        || is_block_anchor(line)
}

fn is_comment_line(line: &str) -> bool {
    line.starts_with("//") && !is_comment_delimiter(line)
}

fn is_block_macro(line: &str) -> Option<&str> {
    let (name, rest) = line.split_once("::")?;
    if name.is_empty()
        || !name.chars().next()?.is_ascii_lowercase()
        || !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_'))
    {
        return None;
    }
    let open = rest.find('[')?;
    (rest.ends_with(']') && !rest[..open].contains(char::is_whitespace)).then_some(name)
}

fn heading_level(line: &str) -> Option<(usize, &str)> {
    for marker in ['=', '#'] {
        let count = line.chars().take_while(|c| *c == marker).count();
        if (1..=6).contains(&count) {
            if let Some(title) = line[count..].strip_prefix(' ') {
                if !title.trim().is_empty() {
                    return Some((count, title.trim()));
                }
            }
        }
    }
    None
}

enum Marker<'a> {
    Unordered(usize, &'a str),
    Ordered(usize, Option<u32>, &'a str),
    Description(&'a str, &'a str, &'a str),
    Callout(&'a str),
}

fn list_marker(line: &str) -> Option<Marker<'_>> {
    let trimmed = line.trim_start();
    let first = trimmed.chars().next()?;
    if first == '*' || first == '-' {
        let count = trimmed.chars().take_while(|c| *c == first).count();
        if let Some(text) = trimmed[count..].strip_prefix(' ') {
            if count <= 5 && (first == '*' || count == 1) {
                return Some(Marker::Unordered(count, text.trim()));
            }
        }
    }
    if first == '.' {
        let count = trimmed.chars().take_while(|c| *c == '.').count();
        if let Some(text) = trimmed[count..].strip_prefix(' ') {
            if count <= 5 {
                return Some(Marker::Ordered(count, None, text.trim()));
            }
        }
    }
    if first.is_ascii_digit() {
        let digits = trimmed.chars().take_while(char::is_ascii_digit).count();
        if let Some(text) = trimmed[digits..].strip_prefix(". ") {
            return Some(Marker::Ordered(
                1,
                trimmed[..digits].parse().ok(),
                text.trim(),
            ));
        }
    }
    if first == '<' {
        let close = trimmed.find('>')?;
        let tag = &trimmed[1..close];
        if (tag == "." || (!tag.is_empty() && tag.bytes().all(|b| b.is_ascii_digit())))
            && trimmed[close + 1..].starts_with(' ')
        {
            return Some(Marker::Callout(trimmed));
        }
    }
    for delimiter in ["::::", ":::", "::", ";;"] {
        if let Some(at) = trimmed.find(delimiter) {
            let term = trimmed[..at].trim_end();
            let after = &trimmed[at + delimiter.len()..];
            if !term.is_empty()
                && !term.contains(['[', ']'])
                && (after.is_empty() || after.starts_with(' '))
            {
                return Some(Marker::Description(delimiter, term, after.trim()));
            }
        }
    }
    None
}

fn join_lines(lines: &[&str]) -> String {
    let mut joined = String::new();
    for (index, line) in lines.iter().enumerate() {
        let line = line.trim_start();
        if line.is_empty() {
            continue;
        }
        if !joined.is_empty() {
            joined.push(' ');
        }
        match line.strip_suffix(" +") {
            Some(stripped) if index + 1 < lines.len() => {
                joined.push_str(stripped);
                joined.push('\n');
            }
            _ => joined.push_str(line),
        }
    }
    joined.replace("\n ", "\n")
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&'a str> {
        self.lines.get(self.pos).copied()
    }

    fn at_attribute_line(&self) -> bool {
        self.peek().is_some_and(is_attribute_line)
            && self.lines[self.pos..]
                .iter()
                .take(ATTRIBUTE_LINE_LOOKAHEAD)
                .find(|line| {
                    if is_attribute_line(line) {
                        styles_a_paragraph(line)
                    } else {
                        !is_comment_line(line) && !is_attribute_entry(line)
                    }
                })
                .is_some_and(|line| starts_styled_block(line))
    }

    fn header(&mut self) -> Outcome {
        let mut index = 0;
        while let Some(line) = self.lines.get(index) {
            if line.trim().is_empty() || is_attribute_entry(line) || line.starts_with("//") {
                index += 1;
            } else {
                break;
            }
        }
        let Some(title) = self
            .lines
            .get(index)
            .and_then(|line| line.strip_prefix("= "))
            .map(str::trim)
            .filter(|title| !title.is_empty())
        else {
            return Ok(());
        };
        let entries = self.lines[..index]
            .iter()
            .filter(|line| is_attribute_entry(line))
            .count();
        self.builder.note_many(Note::Definition, entries);
        self.builder.metadata.title = Some(title.to_owned());
        let runs = adoc_inline::runs(title, &mut self.builder);
        self.builder.push_heading(1, runs)?;
        self.pos = index + 1;
        while let Some(line) = self.peek().filter(|line| !line.trim().is_empty()) {
            self.pos += 1;
            if is_attribute_entry(line) {
                self.builder.note(Note::Definition);
            } else if !line.starts_with("//") {
                let runs = adoc_inline::runs(line.trim(), &mut self.builder);
                self.builder.push_paragraph(runs)?;
            }
        }
        Ok(())
    }

    fn blocks(&mut self, end: Option<&str>, depth: usize) -> Outcome {
        while let Some(line) = self.peek() {
            self.builder.tick()?;
            if end == Some(line) {
                self.take_attrs();
                self.pos += 1;
                return Ok(());
            }
            self.block(depth, false)?;
        }
        Ok(())
    }

    fn take_attrs(&mut self) -> Attrs {
        std::mem::take(&mut self.attrs)
    }

    fn skip_until(&mut self, closing: &str) {
        self.pos += 1;
        while let Some(line) = self.peek() {
            self.pos += 1;
            if line == closing {
                break;
            }
        }
    }

    fn block(&mut self, depth: usize, continuation: bool) -> Outcome {
        let Some(line) = self.peek() else {
            return Ok(());
        };
        if line.trim().is_empty() {
            self.after_blank = true;
            self.pos += 1;
            return Ok(());
        }
        if is_comment_delimiter(line) {
            self.skip_until(line);
            return Ok(());
        }
        if line.starts_with("//") {
            self.pos += 1;
            return Ok(());
        }
        if line.starts_with("include::") {
            self.builder.note(Note::Include);
            self.pos += 1;
            return Ok(());
        }
        if is_conditional(line) {
            self.builder.note(Note::Conditional);
            self.pos += 1;
            return Ok(());
        }
        if is_attribute_entry(line) {
            self.builder.note(Note::Definition);
            while self.peek().is_some_and(|line| line.ends_with(" \\")) {
                self.pos += 1;
            }
            self.pos += 1;
            return Ok(());
        }
        if adoc_inline::anchor(line) == Some(line.len()) {
            self.pos += 1;
            return Ok(());
        }
        if is_attribute_line(line) {
            self.attrs = self.take_attrs().followed_by(&line[1..line.len() - 1]);
            self.attrs.after_blank = self.after_blank;
            self.pos += 1;
            return Ok(());
        }
        let marker = list_marker(line);
        if marker.is_none() && !continuation {
            self.lists.clear();
        }
        if is_block_title(line) {
            let runs = adoc_inline::runs(&line[1..], &mut self.builder);
            let runs = runs.into_iter().map(|mut run| {
                run.style.bold = true;
                run
            });
            self.builder.push_paragraph(runs.collect())?;
            self.pos += 1;
            return Ok(());
        }
        if let Some((level, title)) = heading_level(line) {
            self.take_attrs();
            let runs = adoc_inline::runs(title, &mut self.builder);
            self.builder.push_heading(level, runs)?;
            self.pos += 1;
            return Ok(());
        }
        if let Some(kind) = delimiter_kind(line) {
            return self.delimited(kind, line, depth);
        }
        if line == "<<<" {
            self.take_attrs();
            self.builder.blocks.push(DocumentBlock::PageBreak);
            self.pos += 1;
            return Ok(());
        }
        if line.len() >= 3 && line.bytes().all(|byte| byte == b'\'') {
            self.take_attrs();
            self.builder.note(Note::ThematicBreak);
            self.pos += 1;
            return Ok(());
        }
        if let Some(name) = is_block_macro(line) {
            return self.block_macro(name, line);
        }
        match marker {
            Some(marker) => self.list_item(marker, depth),
            None => self.paragraph(continuation),
        }
    }

    fn block_macro(&mut self, name: &str, line: &str) -> Outcome {
        self.take_attrs();
        self.pos += 1;
        if name == "image" {
            self.builder.note(Note::Image);
            let inner = &line[line.find('[').unwrap_or(0) + 1..line.len() - 1];
            let alt = inner
                .split(',')
                .next()
                .unwrap_or("")
                .trim()
                .trim_matches('"');
            let text = if alt.is_empty() || alt.contains('=') {
                "[image]".to_owned()
            } else {
                format!("[image: {alt}]")
            };
            return self.builder.push_paragraph(vec![plain(&text)]);
        }
        self.builder.note(Note::Macro);
        Ok(())
    }

    fn collect_raw(&mut self, closing: &str, fenced: bool) -> Vec<&'a str> {
        self.pos += 1;
        let mut body = Vec::new();
        while let Some(line) = self.peek() {
            self.pos += 1;
            if line == closing || (fenced && line.starts_with("```")) {
                break;
            }
            body.push(line);
        }
        body
    }

    fn code_lines(&mut self, body: Vec<&'a str>, attrs: &Attrs) -> Outcome {
        let included = body.iter().filter(|l| l.starts_with("include::")).count();
        self.builder.note_many(Note::Include, included);
        let body: Vec<&str> = body
            .into_iter()
            .filter(|line| !line.starts_with("include::"))
            .collect();
        let callouts = body
            .iter()
            .filter(|line| {
                line.trim_end().ends_with('>')
                    && line.rfind("<").is_some_and(|at| {
                        let tag = &line[at + 1..line.len() - 1];
                        !tag.is_empty() && tag.bytes().all(|b| b.is_ascii_digit())
                    })
            })
            .count();
        self.builder.note_many(Note::Callout, callouts);
        let diagram = (attrs.style == "source" && DIAGRAM_LANGUAGES.contains(&attrs.language()))
            || DIAGRAM_LANGUAGES.contains(&attrs.style.as_str());
        if diagram {
            self.builder.note(Note::Diagram);
            self.builder.push_code(&body)
        } else {
            self.builder.push_code_block(&body)
        }
    }

    fn delimited(&mut self, kind: char, line: &'a str, depth: usize) -> Outcome {
        let attrs = self.take_attrs();
        match kind {
            '-' | '.' | '`' => {
                let mut attrs = attrs;
                if kind == '`' {
                    let language = line[3..].trim().to_owned();
                    attrs.style = "source".into();
                    attrs.positional = vec!["source".into(), language];
                }
                let body = self.collect_raw(line, kind == '`');
                self.code_lines(body, &attrs)
            }
            '+' => {
                let body = self.collect_raw(line, false);
                if MATH_STYLES.contains(&attrs.style.as_str()) {
                    self.builder.note(Note::Math);
                    self.builder.push_code(&body)
                } else {
                    self.builder.note(Note::Raw);
                    Ok(())
                }
            }
            '|' | ',' | ':' | '!' => {
                let body = self.collect_raw(line, false);
                self.table(kind, &attrs, &body)
            }
            _ => {
                self.pos += 1;
                let inner = self.builder.enter(depth)?;
                let admonition = ADMONITIONS
                    .iter()
                    .find(|(name, _)| attrs.style.eq_ignore_ascii_case(name));
                let quoted = QUOTE_STYLES.contains(&attrs.style.as_str());
                match (kind, admonition) {
                    ('=', Some((_, label))) => {
                        self.builder.note(Note::QuoteFlattened);
                        self.builder.push_label(label)?;
                    }
                    ('=' | '*', _) => self.builder.note(Note::SidebarFlattened),
                    _ if kind == '_' || quoted => self.builder.note(Note::QuoteFlattened),
                    _ => {}
                }
                let lists = std::mem::take(&mut self.lists);
                self.blocks(Some(line), inner)?;
                self.lists = lists;
                self.after_blank = false;
                if kind == '_' || quoted {
                    self.credit(&attrs)?;
                }
                Ok(())
            }
        }
    }

    fn credit(&mut self, attrs: &Attrs) -> Outcome {
        let mut unnamed = attrs.positional.iter().skip(1);
        let author = attrs.attribution.as_ref().or_else(|| unnamed.next());
        let source = attrs.citetitle.as_ref().or_else(|| unnamed.next());
        let credit = author
            .into_iter()
            .chain(source)
            .chain(unnamed)
            .filter(|part| !part.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        if credit.is_empty() {
            return Ok(());
        }
        self.builder
            .push_paragraph(vec![plain(&format!("— {credit}"))])
    }

    fn open_list(&mut self, marker: &'a str, attrs: &Attrs, dots: usize) -> &mut OpenList<'a> {
        let open = self.lists.iter().position(|open| open.marker == marker);
        let at = open.unwrap_or(self.lists.len());
        self.lists.truncate(at + usize::from(!attrs.after_blank));
        if at == self.lists.len() {
            self.lists.push(OpenList {
                marker,
                next: attrs.start.unwrap_or(1),
                format: attrs.list_format(dots),
            });
        }
        &mut self.lists[at]
    }

    fn list_item(&mut self, marker: Marker<'a>, depth: usize) -> Outcome {
        let attrs = self.take_attrs();
        self.after_blank = false;
        let prefix = self.lines[self.pos].split_whitespace().next().unwrap_or("");
        self.pos += 1;
        match marker {
            Marker::Unordered(level, text) => {
                self.open_list(prefix, &attrs, level);
                let text = self.item_text(text);
                let runs = adoc_inline::runs(&text, &mut self.builder);
                self.builder.push_list_item(level - 1, None, runs)?;
            }
            Marker::Ordered(level, explicit, text) => {
                let key = if prefix.starts_with('.') { prefix } else { "." };
                let list = self.open_list(key, &attrs, level);
                let number = explicit.unwrap_or(list.next);
                list.next = number.saturating_add(1);
                let format = if number == 0 { "1" } else { list.format };
                let text = self.item_text(text);
                let runs = adoc_inline::runs(&text, &mut self.builder);
                let marker = format!("{}.", format_number(number, format));
                self.builder
                    .push_marked_item(level - 1, Some(number), marker, runs)?;
            }
            Marker::Description(delimiter, term, text) => {
                self.open_list(delimiter, &attrs, 1);
                self.builder.note(Note::DefinitionListFlattened);
                let mut runs = adoc_inline::runs(term, &mut self.builder);
                for run in &mut runs {
                    run.style.bold = true;
                }
                self.builder.push_paragraph(runs)?;
                let text = self.item_text(text);
                let runs = adoc_inline::runs(&text, &mut self.builder);
                self.builder.push_paragraph(runs)?;
            }
            Marker::Callout(text) => {
                self.builder.note(Note::Callout);
                let text = self.item_text(text);
                let runs = adoc_inline::runs(&text, &mut self.builder);
                self.builder.push_paragraph(runs)?;
            }
        }
        while self.peek() == Some("+") {
            self.pos += 1;
            self.builder.tick()?;
            let inner = self.builder.enter(depth)?;
            while self.peek().is_some_and(introduces_block) {
                self.block(inner, true)?;
            }
            self.block(inner, true)?;
        }
        Ok(())
    }

    fn item_text(&mut self, first: &str) -> String {
        let mut lines = vec![first];
        while let Some(line) = self.peek() {
            if line.trim().is_empty()
                || line == "+"
                || list_marker(line).is_some()
                || delimiter_kind(line).is_some()
                || self.at_attribute_line()
                || is_comment_delimiter(line)
                || line.starts_with("//")
            {
                break;
            }
            lines.push(line);
            self.pos += 1;
        }
        join_lines(&lines)
    }

    fn paragraph(&mut self, continuation: bool) -> Outcome {
        let attrs = self.take_attrs();
        let first = self.peek().unwrap_or("");
        if first.starts_with([' ', '\t']) && !QUOTE_STYLES.contains(&attrs.style.as_str()) {
            return self.literal_paragraph();
        }
        let mut lines = Vec::new();
        while let Some(line) = self.peek() {
            if line.trim().is_empty()
                || delimiter_kind(line).is_some()
                || self.at_attribute_line()
                || is_comment_delimiter(line)
                || is_block_macro(line).is_some()
                || line.starts_with("include::")
                || is_conditional(line)
                || (continuation && (line == "+" || list_marker(line).is_some()))
            {
                break;
            }
            self.pos += 1;
            if !line.starts_with("//") {
                lines.push(line);
            }
        }
        if lines.is_empty() {
            return Ok(());
        }
        if matches!(attrs.style.as_str(), "source" | "listing" | "literal") {
            return self.code_lines(lines, &attrs);
        }
        if MATH_STYLES.contains(&attrs.style.as_str()) {
            self.builder.note(Note::Math);
            return self.builder.push_code(&lines);
        }
        let mut label: Option<&str> = ADMONITIONS
            .iter()
            .find(|(name, _)| attrs.style.eq_ignore_ascii_case(name))
            .map(|(_, label)| *label);
        let mut text = join_lines(&lines);
        if label.is_none() {
            for (name, text_label) in ADMONITIONS {
                if let Some(rest) = text.strip_prefix(&format!("{name}: ")) {
                    label = Some(text_label);
                    text = rest.to_owned();
                    break;
                }
            }
        }
        let runs = adoc_inline::runs(&text, &mut self.builder);
        match label {
            Some(label) => {
                self.builder.note(Note::QuoteFlattened);
                self.builder.push_labelled(label, runs)
            }
            None if QUOTE_STYLES.contains(&attrs.style.as_str()) => {
                self.builder.note(Note::QuoteFlattened);
                self.builder.push_paragraph(runs)?;
                self.credit(&attrs)
            }
            None => self.builder.push_paragraph(runs),
        }
    }

    fn literal_paragraph(&mut self) -> Outcome {
        let mut body = Vec::new();
        while let Some(line) = self.peek() {
            if line.trim().is_empty() || !line.starts_with([' ', '\t']) {
                break;
            }
            body.push(line);
            self.pos += 1;
        }
        let indent = body
            .iter()
            .map(|line| line.len() - line.trim_start_matches([' ', '\t']).len())
            .min()
            .unwrap_or(0);
        let dedented: Vec<&str> = body.iter().map(|line| &line[indent..]).collect();
        self.builder.push_code_block(&dedented)
    }

    fn table(&mut self, kind: char, attrs: &Attrs, body: &[&str]) -> Outcome {
        let mut rows: Vec<Vec<String>> = Vec::new();
        let mut simplified = false;
        let delimiter = match (kind, attrs.format.as_str()) {
            (',', _) | ('|', "csv") => Some(','),
            (':', _) | ('|', "dsv") => Some(':'),
            ('|', "tsv") => Some('\t'),
            _ => None,
        };
        let bar = if kind == '!' { '!' } else { '|' };
        let separator = attrs.separator.unwrap_or(delimiter.unwrap_or(bar));
        let extra = usize::from(delimiter.is_some());
        let count = |line: &&str| line.matches(separator).count() + extra;
        self.builder.check_cells(body.iter().map(count).sum())?;
        if let Some(delimiter) = delimiter {
            let mut lines = body;
            while let Some((line, following)) = lines.split_first() {
                self.builder.tick()?;
                lines = following;
                if !line.trim().is_empty() {
                    rows.push(split_record(line, &mut lines, separator, delimiter != ':'));
                }
            }
        } else {
            let mut cells: Vec<String> = Vec::new();
            let mut first_line_cells = None;
            for line in body {
                self.builder.tick()?;
                if line.trim().is_empty() {
                    continue;
                }
                let parts = split_cells(line, separator);
                let (before, mut spec) = match parts.len() {
                    1 => (parts[0].as_str(), PLAIN_CELL),
                    _ => split_spec(&parts[0], true),
                };
                let before = before.trim();
                if before.is_empty() {
                    if !cells.is_empty() {
                        first_line_cells.get_or_insert(cells.len());
                    }
                } else if let Some(last) = cells.last_mut() {
                    last.push(' ');
                    last.push_str(before);
                } else if !is_comment_line(line)
                    && !is_conditional(line)
                    && !line.starts_with("include::")
                {
                    cells.push(before.to_owned());
                }
                for (index, part) in parts.iter().enumerate().skip(1) {
                    let (text, next) = if index + 1 < parts.len() {
                        split_spec(part, false)
                    } else {
                        (part.as_str(), PLAIN_CELL)
                    };
                    let text = text.trim();
                    let copies = spec.repeat.saturating_sub(1) as usize;
                    self.builder
                        .charge(copies, text.len().saturating_mul(copies))?;
                    simplified |= spec.simplified;
                    for _ in 0..spec.repeat {
                        cells.push(text.to_owned());
                    }
                    #[cfg(test)]
                    super::build::count_built(spec.columns.min(64) as usize);
                    for _ in 1..spec.columns.min(64) {
                        cells.push(String::new());
                    }
                    self.builder.check_cells(cells.len())?;
                    spec = next;
                }
            }
            let first = first_line_cells.unwrap_or(cells.len());
            let columns = attrs.columns.filter(|c| *c > 0).unwrap_or(first.max(1));
            for chunk in cells.chunks(columns) {
                rows.push(chunk.to_vec());
            }
        }
        if simplified {
            self.builder.note(Note::TableSimplified);
        }
        let mut converted = Vec::new();
        for row in rows {
            let mut cells = Vec::new();
            for cell in row {
                let runs = adoc_inline::runs(cell.trim(), &mut self.builder);
                cells.push(self.builder.cell(runs)?);
            }
            converted.push(cells);
        }
        self.builder.push_table(converted)
    }
}

fn split_record(line: &str, following: &mut &[&str], separator: char, quotes: bool) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut rest = line;
    while split_fields(rest, separator, quotes, &mut fields, &mut current) {
        let Some((value, used, after)) = quoted_remainder(following, separator, '"') else {
            break;
        };
        current.push_str(&value);
        *following = &following[used..];
        rest = after;
    }
    fields.push(current);
    #[cfg(test)]
    super::build::count_built(fields.len());
    fields
}

fn split_fields(
    line: &str,
    separator: char,
    quotes: bool,
    fields: &mut Vec<String>,
    current: &mut String,
) -> bool {
    let mut quoted = false;
    let mut characters = line.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '"' if quoted && characters.peek() == Some(&'"') => {
                characters.next();
                current.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if quotes && current.trim().is_empty() => quoted = true,
            '\\' if !quotes && characters.next_if_eq(&separator).is_some() => {
                current.push(separator)
            }
            c if c == separator && !quoted => fields.push(std::mem::take(current)),
            c => current.push(c),
        }
    }
    quoted
}

fn split_cells(line: &str, separator: char) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut characters = line.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\\' if characters.peek() == Some(&separator) => {
                characters.next();
                parts
                    .last_mut()
                    .unwrap_or(&mut String::new())
                    .push(separator);
            }
            c if c == separator => parts.push(String::new()),
            c => parts.last_mut().unwrap_or(&mut String::new()).push(c),
        }
    }
    parts
}

struct CellSpec {
    repeat: u32,
    columns: u32,
    simplified: bool,
}

const PLAIN_CELL: CellSpec = CellSpec {
    repeat: 1,
    columns: 1,
    simplified: false,
};

fn parse_spec(token: &str) -> Option<CellSpec> {
    let mut spec = PLAIN_CELL;
    let mut rest = token;
    if let Some((factor, after)) = token.split_once(['*', '+']) {
        let (columns, rows) = factor.split_once('.').unwrap_or((factor, ""));
        let count = |digits: &str| match digits {
            "" => Some(1),
            _ if digits.bytes().all(|byte| byte.is_ascii_digit()) => digits.parse().ok(),
            _ => None,
        };
        let (columns, _) = (count(columns)?, count(rows)?);
        if factor.is_empty() {
            return None;
        }
        if token.as_bytes()[factor.len()] == b'*' {
            spec.repeat = columns.max(1);
        } else {
            spec.columns = columns;
            spec.simplified = true;
        }
        rest = after;
    }
    let rest = rest.strip_prefix(['<', '^', '>']).unwrap_or(rest);
    let style = rest
        .strip_prefix('.')
        .and_then(|rest| rest.strip_prefix(['<', '^', '>']))
        .unwrap_or(rest);
    spec.simplified |= style == "a";
    (!token.is_empty() && matches!(style, "" | "a" | "d" | "e" | "h" | "l" | "m" | "s" | "v"))
        .then_some(spec)
}

fn split_spec(part: &str, line_start: bool) -> (&str, CellSpec) {
    if line_start {
        if let Some(spec) = parse_spec(part.trim_start()) {
            return ("", spec);
        }
    }
    part.rfind([' ', '\t'])
        .and_then(|at| Some((&part[..at], parse_spec(&part[at + 1..])?)))
        .unwrap_or((part, PLAIN_CELL))
}
