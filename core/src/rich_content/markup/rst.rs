use std::borrow::Cow;

use super::build::{bold, plain, Builder, Note};
use super::rst_inline::{self, normalize_name, Targets, ANONYMOUS, DEFAULT_ROLE};
use super::rst_table;
use super::{quoted_remainder, MarkupReadError, MAX_INLINE_SPAN};
use crate::rich_content::{Diagnostic, Document, Run, TableCell};

type Outcome = Result<(), MarkupReadError>;

const ADMONITIONS: [&str; 11] = [
    "attention",
    "caution",
    "danger",
    "error",
    "hint",
    "important",
    "note",
    "tip",
    "warning",
    "seealso",
    "todo",
];

const ADMONITION_OPTIONS: [&str; 3] = ["class", "name", "collapsible"];

const TITLED_DIRECTIVES: [&str; 6] = [
    "admonition",
    "csv-table",
    "list-table",
    "sidebar",
    "table",
    "topic",
];

const CONTENT_DIRECTIVES: [&str; 8] = [
    "container",
    "compound",
    "epigraph",
    "pull-quote",
    "highlights",
    "versionadded",
    "versionchanged",
    "deprecated",
];

const DEFINITION_DIRECTIVES: [&str; 19] = [
    "role",
    "default-role",
    "meta",
    "sectnum",
    "section-numbering",
    "title",
    "replace",
    "unicode",
    "date",
    "highlight",
    "class",
    "cssclass",
    "tabularcolumns",
    "index",
    "module",
    "currentmodule",
    "header",
    "footer",
    "contents",
];

const DOMAIN_DIRECTIVES: [&str; 14] = [
    "function",
    "class",
    "method",
    "classmethod",
    "staticmethod",
    "attribute",
    "data",
    "exception",
    "decorator",
    "describe",
    "option",
    "cmdoption",
    "envvar",
    "glossary",
];

const DIAGRAM_DIRECTIVES: [&str; 5] = ["uml", "graphviz", "mermaid", "plantuml", "digraph"];

pub(super) fn parse(
    text: &str,
    dropped: Vec<Diagnostic>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Document, MarkupReadError> {
    let expanded: Cow<str> = if text.contains('\t') {
        Cow::Owned(expand_tabs(text))
    } else {
        Cow::Borrowed(text)
    };
    let lines: Vec<&str> = expanded.split('\n').map(str::trim_end).collect();
    let targets = collect_targets(&lines);
    let mut parser = Parser {
        builder: Builder::new(cancelled),
        targets: &targets,
        styles: Vec::new(),
        pending: None,
        list_level: 0,
    };
    let region = Region {
        lines: &lines,
        lo: 0,
        hi: lines.len(),
        strip: 0,
        head: None,
    };
    parser.blocks(region, 0)?;
    parser.builder.finish(dropped)
}

fn expand_tabs(text: &str) -> String {
    let mut expanded = String::new();
    let mut column = 0;
    for character in text.chars() {
        match character {
            '\t' => {
                let width = 8 - column % 8;
                for _ in 0..width {
                    expanded.push(' ');
                }
                column += width;
            }
            '\n' => {
                expanded.push('\n');
                column = 0;
            }
            other => {
                expanded.push(other);
                column += 1;
            }
        }
    }
    expanded
}

fn collect_targets<'a>(lines: &[&'a str]) -> Targets<'a> {
    let mut raw = Targets::new();
    let mut names: Vec<String> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        names.extend(
            line.split("_`")
                .skip(1)
                .filter_map(|tail| Some(normalize_name(&tail[..tail.find('`')?]))),
        );
        if line.starts_with(DEFAULT_ROLE) {
            names.push(DEFAULT_ROLE.to_owned());
        }
        if index > 0 && is_adornment(line) {
            names.push(normalize_name(lines[index - 1]));
        }
        if line.starts_with(".. __:") || line.starts_with("__ ") {
            names.push(ANONYMOUS.to_owned());
        }
        if let Some((label, _)) = line
            .strip_prefix(".. [")
            .and_then(|tail| tail.split_once(']'))
        {
            names.push(normalize_name(&format!("[{label}]")));
            names.push(normalize_name(label.trim_start_matches('#')));
        }
        let Some(rest) = line.strip_prefix(".. _") else {
            continue;
        };
        let (name, value) = if let Some(quoted) = rest.strip_prefix('`') {
            let Some(end) = quoted.find("`:") else {
                continue;
            };
            (&quoted[..end], quoted[end + 2..].trim())
        } else {
            let Some(end) = rest
                .find(": ")
                .or_else(|| rest.strip_suffix(':').map(str::len))
            else {
                continue;
            };
            (&rest[..end], rest[end..].trim_start_matches(':').trim())
        };
        let value = if value.is_empty() {
            lines
                .get(index + 1)
                .filter(|next| next.starts_with(' '))
                .map_or("", |next| next.trim())
        } else {
            value
        };
        raw.insert(normalize_name(name), value);
    }
    for name in names {
        raw.entry(name).or_default();
    }
    let snapshot = raw.clone();
    for value in raw.values_mut() {
        for _ in 0..8 {
            match value
                .strip_suffix('_')
                .filter(|alias| alias.len() < MAX_INLINE_SPAN)
                .and_then(|alias| snapshot.get(&normalize_name(alias.trim_matches('`'))))
            {
                Some(next) => *value = next,
                None => break,
            }
        }
    }
    raw.retain(|_, value| !value.ends_with('_'));
    raw
}

#[derive(Clone, Copy)]
struct Region<'a> {
    lines: &'a [&'a str],
    lo: usize,
    hi: usize,
    strip: usize,
    head: Option<&'a str>,
}

impl<'a> Region<'a> {
    fn get(&self, index: usize) -> &'a str {
        if index == self.lo {
            if let Some(head) = self.head {
                return head;
            }
        }
        let line = self.lines[index];
        if line.trim().is_empty() {
            ""
        } else {
            line.get(self.strip..).unwrap_or("")
        }
    }

    fn sub(&self, lo: usize, hi: usize, indent: usize, head: Option<&'a str>) -> Region<'a> {
        Region {
            lines: self.lines,
            lo,
            hi,
            strip: self.strip + indent,
            head,
        }
    }

    fn indent_of(&self, index: usize) -> usize {
        self.get(index)
            .bytes()
            .take_while(|byte| *byte == b' ')
            .count()
    }

    fn lines(&self, from: usize, to: usize) -> Vec<&'a str> {
        let mut lines = Vec::new();
        for index in from..to {
            lines.push(self.get(index));
        }
        lines
    }

    fn blank(&self, index: usize) -> bool {
        self.get(index).trim().is_empty()
    }

    fn extent(&self, from: usize, minimum: usize) -> usize {
        let mut end = from;
        while end < self.hi && (self.blank(end) || self.indent_of(end) >= minimum) {
            end += 1;
        }
        while end > from && self.blank(end - 1) {
            end -= 1;
        }
        end
    }

    fn min_indent(&self, from: usize, to: usize) -> usize {
        (from..to)
            .filter(|index| !self.blank(*index))
            .map(|index| self.indent_of(index))
            .min()
            .unwrap_or(0)
    }
}

struct Parser<'a> {
    builder: Builder<'a>,
    targets: &'a Targets<'a>,
    styles: Vec<(char, bool)>,
    pending: Option<(usize, Option<u32>)>,
    list_level: usize,
}

fn holds_blocks(cell: &[String]) -> bool {
    cell.iter().any(|line| {
        line.is_empty()
            || line == ".."
            || line.ends_with("::")
            || [".. ", "| ", ">>> "]
                .iter()
                .any(|mark| line.starts_with(mark))
            || bullet(line).is_some_and(|(_, text)| !text.is_empty())
            || (cell.len() > 1 && enumerated(line).is_some())
            || rst_table::is_grid_border(line)
            || rst_table::is_simple_border(line)
    })
}

fn is_adornment(line: &str) -> bool {
    let mut characters = line.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    line.len() >= 2
        && !first.is_alphanumeric()
        && !first.is_whitespace()
        && first.is_ascii_punctuation()
        && characters.all(|character| character == first)
}

fn bullet(line: &str) -> Option<(usize, &str)> {
    let first = line.chars().next()?;
    if !matches!(first, '*' | '+' | '-' | '•' | '‣' | '⁃') {
        return None;
    }
    let rest = &line[first.len_utf8()..];
    let text = rest.trim_start_matches(' ');
    if rest.starts_with(' ') && (!text.is_empty() || rest.len() == 1) {
        Some((first.len_utf8() + rest.len() - text.len(), text))
    } else {
        None
    }
}

fn enumerated(line: &str) -> Option<(usize, Option<u32>, &str)> {
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    let (token_len, number) = if digits > 0 {
        (digits, line[..digits].parse::<u32>().ok())
    } else if line.starts_with('#') {
        (1, None)
    } else {
        return None;
    };
    let rest = &line[token_len..];
    let rest = rest.strip_prefix('.').or_else(|| rest.strip_prefix(')'))?;
    let text = rest.trim_start_matches(' ');
    (rest.starts_with(' ') && !text.is_empty()).then_some((
        token_len + 1 + rest.len() - text.len(),
        number,
        text,
    ))
}

fn field(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix(':')?;
    let end = rest.find(':')?;
    let name = &rest[..end];
    let after = &rest[end + 1..];
    (!name.is_empty()
        && !name.starts_with(' ')
        && !name.ends_with(' ')
        && (after.is_empty() || after.starts_with(' ')))
    .then_some((name, after.trim()))
}

fn directive(rest: &str) -> Option<(&str, &str)> {
    let end = rest.find("::")?;
    let name = &rest[..end];
    let name = name.strip_suffix(' ').unwrap_or(name);
    let after = &rest[end + 2..];
    (!name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '+' | '.'))
        && (after.is_empty() || after.starts_with(' ')))
    .then_some((name, after.trim()))
}

impl<'a> Parser<'a> {
    fn paragraph_runs(&mut self, text: &str) -> Vec<Run> {
        rst_inline::runs(text, self.targets, &mut self.builder)
    }

    fn emit_paragraph(&mut self, runs: Vec<Run>) -> Outcome {
        match self.pending.take() {
            Some((level, number)) => self.builder.push_list_item(level, number, runs),
            None => self.builder.push_paragraph(runs),
        }
    }

    fn emit_text(&mut self, text: &str) -> Outcome {
        let runs = self.paragraph_runs(text);
        self.emit_paragraph(runs)
    }

    fn blocks(&mut self, region: Region<'a>, depth: usize) -> Outcome {
        let mut index = region.lo;
        while index < region.hi {
            self.builder.tick()?;
            if region.blank(index) {
                index += 1;
                continue;
            }
            let inner = self.builder.enter(depth)?;
            index = self.block(region, index, depth, inner)?;
        }
        Ok(())
    }

    fn block(
        &mut self,
        region: Region<'a>,
        index: usize,
        depth: usize,
        inner: usize,
    ) -> Result<usize, MarkupReadError> {
        let line = region.get(index);
        let indent = region.indent_of(index);
        if indent > 0 {
            let end = region.extent(index, 1);
            let minimum = region.min_indent(index, end);
            self.pending = None;
            self.builder.note(Note::QuoteFlattened);
            self.blocks(region.sub(index, end, minimum, None), inner)?;
            return Ok(end);
        }
        if line == ".." && (index + 1 == region.hi || region.blank(index + 1)) {
            return Ok(index + 1);
        }
        if line == ".." || line.starts_with(".. ") {
            let end = region.extent(index + 1, 1).max(index + 1);
            self.explicit(region, index, end, inner)?;
            return Ok(end);
        }
        if let Some(next) = self.title_end(region, index) {
            return self.title(region, index, next);
        }
        if is_adornment(line) && line.len() >= 4 {
            self.builder.note(Note::ThematicBreak);
            return Ok(index + 1);
        }
        if let Some((offset, _)) = bullet(line) {
            let _ = offset;
            return self.list(region, index, inner, true);
        }
        if enumerated(line).is_some() {
            return self.list(region, index, inner, false);
        }
        if let Some((name, body)) = field(line) {
            return self.field(region, index, name, body);
        }
        if line == "|" || line.starts_with("| ") {
            return self.line_block(region, index);
        }
        if line.starts_with(">>> ") {
            let end = self.paragraph_end(region, index);
            let body = region.lines(index, end);
            self.pending = None;
            self.builder.push_code_block(&body)?;
            return Ok(end);
        }
        if rst_table::is_grid_border(line) {
            let end = (index..region.hi)
                .find(|at| !region.get(*at).starts_with(['+', '|']))
                .unwrap_or(region.hi);
            return self.table(region, index, end, inner, rst_table::grid);
        }
        if rst_table::is_simple_border(line) {
            if let Some(end) = self.simple_end(region, index) {
                return self.table(region, index, end, inner, rst_table::simple);
            }
        }
        if index + 1 < region.hi
            && !region.blank(index + 1)
            && region.indent_of(index + 1) > 0
            && !line.ends_with("::")
        {
            return self.definition(region, index, inner);
        }
        self.paragraph(region, index, depth, inner)
    }

    fn paragraph_end(&self, region: Region<'a>, from: usize) -> usize {
        let mut end = from;
        while end < region.hi && !region.blank(end) {
            end += 1;
        }
        end
    }

    fn title_end(&self, region: Region<'a>, index: usize) -> Option<usize> {
        let line = region.get(index);
        let following = |at: usize| (at < region.hi).then(|| region.get(at));
        if is_adornment(line) {
            let title = following(index + 1)?;
            let under = following(index + 2)?;
            return (!title.trim().is_empty()
                && region.indent_of(index + 1) == 0
                && under == line
                && title.chars().count() <= line.len())
            .then_some(index + 3);
        }
        let under = following(index + 1)?;
        let width = line.chars().count();
        (is_adornment(under) && (under.len() >= width || under.len() >= 4)).then_some(index + 2)
    }

    fn title(
        &mut self,
        region: Region<'a>,
        index: usize,
        next: usize,
    ) -> Result<usize, MarkupReadError> {
        let overline = next - index == 3;
        let (text, adornment) = if overline {
            (region.get(index + 1), region.get(index))
        } else {
            (region.get(index), region.get(index + 1))
        };
        let style = (adornment.chars().next().unwrap_or('='), overline);
        let level = match self.styles.iter().position(|known| *known == style) {
            Some(position) => position + 1,
            None => {
                self.styles.push(style);
                self.styles.len()
            }
        };
        let text = text.trim();
        if self.builder.blocks.is_empty() && self.builder.metadata.title.is_none() {
            self.builder.metadata.title = Some(text.to_owned());
        }
        self.pending = None;
        let runs = self.paragraph_runs(text);
        self.builder.push_heading(level, runs)?;
        Ok(next)
    }

    fn list(
        &mut self,
        region: Region<'a>,
        start: usize,
        depth: usize,
        bulleted: bool,
    ) -> Result<usize, MarkupReadError> {
        let first = region.get(start);
        let marker = first.chars().next().unwrap_or('-');
        let mut index = start;
        let mut counter: Option<u32> = None;
        let level = self.list_level;
        loop {
            self.builder.tick()?;
            let line = region.get(index);
            let (offset, number, text) = if bulleted {
                match bullet(line) {
                    Some((offset, text)) => (offset, None, text),
                    None => break,
                }
            } else {
                match enumerated(line) {
                    Some((offset, number, text)) => (offset, number, text),
                    None => break,
                }
            };
            let end = region.extent(index + 1, offset).max(index + 1);
            let value = if bulleted {
                None
            } else {
                let next = number
                    .or(counter.map(|value| value.saturating_add(1)))
                    .unwrap_or(1);
                counter = Some(next);
                Some(next)
            };
            self.pending = Some((level, value));
            self.list_level += 1;
            let result = self.blocks(region.sub(index, end, offset, Some(text)), depth);
            self.list_level -= 1;
            self.pending = None;
            result?;
            let mut next = end;
            while next < region.hi && region.blank(next) {
                next += 1;
            }
            let same = next < region.hi
                && region.indent_of(next) == 0
                && if bulleted {
                    bullet(region.get(next)).is_some() && region.get(next).starts_with(marker)
                } else {
                    enumerated(region.get(next)).is_some()
                };
            if !same {
                return Ok(end);
            }
            index = next;
        }
        Ok(index)
    }

    fn field(
        &mut self,
        region: Region<'a>,
        index: usize,
        name: &str,
        body: &str,
    ) -> Result<usize, MarkupReadError> {
        let end = region.extent(index + 1, 1).max(index + 1);
        let mut parts = vec![body.to_owned()];
        for at in index + 1..end {
            parts.push(region.get(at).trim().to_owned());
        }
        let text = parts
            .iter()
            .filter(|part| !part.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(" ");
        self.builder.note(Note::FieldListFlattened);
        let mut runs = vec![bold(&format!("{name}:")), plain(" ")];
        runs.extend(self.paragraph_runs(&text));
        self.pending = None;
        self.builder.push_paragraph(runs)?;
        Ok(end)
    }

    fn line_block(&mut self, region: Region<'a>, index: usize) -> Result<usize, MarkupReadError> {
        let mut end = index;
        let mut text = String::new();
        while end < region.hi && !region.blank(end) {
            let line = region.get(end);
            if let Some(rest) = line.strip_prefix('|') {
                if end > index {
                    text.push('\n');
                }
                text.push_str(rest.strip_prefix(' ').unwrap_or(rest));
            } else if region.indent_of(end) > 0 {
                text.push(' ');
                text.push_str(line.trim());
            } else {
                break;
            }
            end += 1;
        }
        self.pending = None;
        self.emit_text(&text)?;
        Ok(end)
    }

    fn definition(
        &mut self,
        region: Region<'a>,
        index: usize,
        depth: usize,
    ) -> Result<usize, MarkupReadError> {
        let end = region.extent(index + 1, 1).max(index + 2);
        let minimum = region.min_indent(index + 1, end);
        let term = region.get(index);
        let term = term.split(" : ").next().unwrap_or(term);
        self.builder.note(Note::DefinitionListFlattened);
        let mut runs = self.paragraph_runs(term);
        for run in &mut runs {
            run.style.bold = true;
        }
        self.pending = None;
        self.builder.push_paragraph(runs)?;
        self.blocks(region.sub(index + 1, end, minimum, None), depth)?;
        Ok(end)
    }

    fn paragraph(
        &mut self,
        region: Region<'a>,
        index: usize,
        _depth: usize,
        inner: usize,
    ) -> Result<usize, MarkupReadError> {
        let end = self.paragraph_end(region, index);
        let text = region
            .lines(index, end)
            .iter()
            .map(|line| line.trim())
            .collect::<Vec<_>>()
            .join(" ");
        let (text, literal) = match text.strip_suffix("::") {
            Some("") => (String::new(), true),
            Some(head) if head.ends_with(' ') => (head.trim_end().to_owned(), true),
            Some(head) => (format!("{head}:"), true),
            None => (text, false),
        };
        if !text.is_empty() {
            self.emit_text(&text)?;
        }
        let mut next = end;
        if literal {
            while next < region.hi && region.blank(next) {
                next += 1;
            }
            if next < region.hi && region.indent_of(next) > 0 {
                let block_end = region.extent(next, 1);
                let minimum = region.min_indent(next, block_end);
                let body: Vec<&str> = region
                    .lines(next, block_end)
                    .iter()
                    .map(|line| line.get(minimum..).unwrap_or(""))
                    .collect();
                self.pending = None;
                self.builder.push_code_block(&body)?;
                next = block_end;
            }
        }
        let _ = inner;
        Ok(next)
    }

    fn simple_end(&self, region: Region<'a>, index: usize) -> Option<usize> {
        let width = region.get(index).len();
        let mut last = None;
        for end in index + 1..region.hi {
            let line = region.get(end);
            let bottom = rst_table::is_simple_rule(line) && line.len() == width;
            if !bottom && !rst_table::is_simple_border(line) {
                continue;
            }
            if end + 1 == region.hi || region.blank(end + 1) {
                let before_heading =
                    last.filter(|_| !rst_table::is_simple_border(line) && region.blank(end - 2));
                return before_heading.or(Some(end + 1));
            }
            if let Some(start) = last {
                let whole = (start..end).all(|at| !region.blank(at));
                return Some(if whole { end + 1 } else { start });
            }
            last = Some(end + 1);
        }
        last
    }

    fn table(
        &mut self,
        region: Region<'a>,
        index: usize,
        end: usize,
        depth: usize,
        read: fn(&[&str]) -> Option<rst_table::Table>,
    ) -> Result<usize, MarkupReadError> {
        let lines = region.lines(index, end);
        self.builder.check_cells(rst_table::most_cells(&lines))?;
        match read(&lines) {
            Some(table) => self.emit_table(table, depth)?,
            None => {
                let text = lines.join(" ");
                self.emit_text(&text)?;
            }
        }
        Ok(end)
    }

    fn emit_table(&mut self, table: rst_table::Table, depth: usize) -> Outcome {
        #[cfg(test)]
        super::build::count_built(table.rows.iter().map(Vec::len).sum());
        let mut simplified = table.simplified;
        let mut rows = Vec::new();
        for row in table.rows {
            let mut cells = Vec::new();
            for cell in row {
                if holds_blocks(&cell) {
                    simplified = true;
                    cells.push(self.cell_blocks(&cell, depth)?);
                } else {
                    let text: Vec<&str> = cell.iter().map(|line| line.trim()).collect();
                    let runs = self.paragraph_runs(&text.join(" "));
                    cells.push(self.builder.cell(runs)?);
                }
            }
            rows.push(cells);
        }
        if simplified {
            self.builder.note(Note::TableSimplified);
        }
        self.pending = None;
        self.builder.push_table(rows)
    }

    fn cell_blocks(&mut self, cell: &[String], depth: usize) -> Result<TableCell, MarkupReadError> {
        let inner = self.builder.enter(depth)?;
        let lines: Vec<&str> = cell.iter().map(String::as_str).collect();
        let mut parser = Parser {
            builder: self.builder.nested(),
            targets: self.targets,
            styles: Vec::new(),
            pending: None,
            list_level: 0,
        };
        let region = Region {
            lines: &lines,
            lo: 0,
            hi: lines.len(),
            strip: 0,
            head: None,
        };
        parser.blocks(region, inner)?;
        let nested = parser.builder.leave();
        Ok(self.builder.absorb(nested))
    }

    fn explicit(&mut self, region: Region<'a>, index: usize, end: usize, depth: usize) -> Outcome {
        let rest = region
            .get(index)
            .strip_prefix("..")
            .unwrap_or("")
            .trim_start();
        self.pending = None;
        if rest.starts_with('_') || rest.starts_with("__") {
            return Ok(());
        }
        if rest.starts_with('[') {
            if let Some(close) = rest.find(']') {
                let label = &rest[..=close];
                let mut parts = vec![rest[close + 1..].trim().to_owned()];
                parts.extend(
                    region
                        .lines(index + 1, end)
                        .iter()
                        .map(|line| line.trim().to_owned()),
                );
                let text = format!(
                    "{label} {}",
                    parts
                        .iter()
                        .filter(|p| !p.is_empty())
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(" ")
                );
                return self.emit_text(text.trim());
            }
        }
        if let Some(substitution) = rest.strip_prefix('|') {
            if let Some(close) = substitution.find('|') {
                let definition = substitution[close + 1..].trim_start();
                let image = directive(definition)
                    .is_some_and(|(name, _)| name.eq_ignore_ascii_case("image"));
                self.builder
                    .note(if image { Note::Image } else { Note::Definition });
                return Ok(());
            }
        }
        let Some((name, argument)) = directive(rest) else {
            return Ok(());
        };
        let name = name.to_ascii_lowercase();
        let body_lo = index + 1;
        let minimum = region.min_indent(body_lo, end);
        let body = region.sub(body_lo, end, minimum, None);
        let titled = TITLED_DIRECTIVES.contains(&name.as_str());
        let lead_end = (body_lo..end)
            .find(|&at| {
                let line = body.get(at);
                body.blank(at)
                    || field(line).is_some()
                    || titled
                        && (bullet(line).is_some()
                            || rst_table::is_grid_border(line)
                            || rst_table::is_simple_border(line))
            })
            .unwrap_or(end);
        let admonition = ADMONITIONS.contains(&name.as_str());
        let mut title = vec![argument];
        if !argument.is_empty()
            && (name == "rubric" || titled && (lead_end..end).any(|at| !body.blank(at)))
        {
            title.extend(body.lines(body_lo, lead_end).into_iter().map(str::trim));
        }
        let mut option_end = if admonition || title.len() > 1 {
            lead_end
        } else {
            body_lo
        };
        let title = title.join(" ");
        let mut options: Vec<(String, String)> = Vec::new();
        while option_end < end {
            match field(body.get(option_end)) {
                Some((key, value)) if !body.blank(option_end) => {
                    options.push((key.to_ascii_lowercase(), value.to_owned()));
                    option_end += 1;
                }
                _ if (admonition
                    || matches!(name.as_str(), "admonition" | "topic" | "sidebar")
                    || options.last().is_some_and(|(key, _)| key == "caption"))
                    && !body.blank(option_end)
                    && body.indent_of(option_end) > body.indent_of(lead_end) =>
                {
                    let Some((_, value)) = options.last_mut() else {
                        break;
                    };
                    if !value.is_empty() {
                        value.push(' ');
                    }
                    value.push_str(body.get(option_end).trim());
                    option_end += 1;
                }
                _ => break,
            }
        }
        let mut content_lo = option_end;
        while content_lo < end && body.blank(content_lo) {
            content_lo += 1;
        }
        let option = |key: &str| {
            options
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, v)| v.as_str())
        };
        match name.as_str() {
            "include" => self.builder.note(Note::Include),
            "raw" => self.builder.note(Note::Raw),
            "code" | "code-block" | "sourcecode" | "parsed-literal" => {
                self.emit_title(option("caption").unwrap_or(""))?;
                let lines = body.lines(content_lo, end);
                if DIAGRAM_DIRECTIVES.contains(&argument) {
                    self.builder.note(Note::Diagram);
                    self.builder.push_code(&lines)?;
                } else {
                    self.builder.push_code_block(&lines)?;
                }
            }
            _ if DIAGRAM_DIRECTIVES.contains(&name.as_str()) => {
                self.builder.note(Note::Diagram);
                self.emit_title(option("caption").unwrap_or(""))?;
                let lines = body.lines(content_lo, end);
                self.builder.push_code(&lines)?;
            }
            "math" => {
                self.builder.note(Note::Math);
                let mut lines: Vec<&str> = Vec::new();
                if !argument.is_empty() {
                    lines.push(argument);
                }
                lines.extend(body.lines(content_lo, end));
                self.builder.push_code(&lines)?;
            }
            "image" | "figure" => {
                self.builder.note(Note::Image);
                let alt = option("alt").unwrap_or("").trim();
                let text = if alt.is_empty() {
                    "[image]".to_owned()
                } else {
                    format!("[image: {alt}]")
                };
                self.builder.push_paragraph(vec![plain(&text)])?;
                if name == "figure" {
                    self.blocks(body.sub(content_lo, end, 0, None), depth)?;
                }
            }
            "csv-table" => {
                self.emit_title(&title)?;
                if option("file").is_some() || option("url").is_some() {
                    self.builder.note(Note::Macro);
                } else {
                    let mut character = |key, default| match option(key).map(csv_character) {
                        Some(read @ (None | Some('\t'))) => {
                            self.builder.note(Note::TableSimplified);
                            read.unwrap_or(default)
                        }
                        Some(Some(read)) => read,
                        None => default,
                    };
                    let (delimiter, quote) = (character("delim", ','), character("quote", '"'));
                    if option("escape").or(option("keepspace")).is_some() {
                        self.builder.note(Note::TableSimplified);
                    }
                    let header = option("header").filter(|header| !header.is_empty());
                    let lines = header
                        .into_iter()
                        .chain((content_lo..end).map(|at| body.get(at)));
                    let count = |line: &str| line.matches(delimiter).count() + 1;
                    self.builder.check_cells(lines.map(count).sum())?;
                    let mut rows: Vec<Vec<String>> = header
                        .map(|header| split_csv(header, &mut &[][..], delimiter, quote))
                        .into_iter()
                        .collect();
                    let content = body.lines(content_lo, end);
                    let mut lines = content.as_slice();
                    while let Some((line, following)) = lines.split_first() {
                        lines = following;
                        if !line.is_empty() {
                            rows.push(split_csv(line, &mut lines, delimiter, quote));
                        }
                    }
                    let mut converted = Vec::new();
                    for row in rows {
                        let mut cells = Vec::new();
                        for cell in row {
                            let runs = self.paragraph_runs(cell.trim());
                            cells.push(self.builder.cell(runs)?);
                        }
                        converted.push(cells);
                    }
                    self.builder.push_table(converted)?;
                }
            }
            "list-table" | "table" => {
                self.builder.note(Note::TableSimplified);
                if !argument.is_empty() {
                    self.emit_title(&title)?;
                }
                self.blocks(body.sub(content_lo, end, 0, None), depth)?;
            }
            "admonition" => {
                self.builder.note(Note::QuoteFlattened);
                self.emit_title(&title)?;
                self.blocks(body.sub(content_lo, end, 0, None), depth)?;
            }
            "topic" | "sidebar" => {
                self.builder.note(Note::SidebarFlattened);
                self.emit_title(&title)?;
                self.emit_title(option("subtitle").unwrap_or(""))?;
                self.blocks(body.sub(content_lo, end, 0, None), depth)?;
            }
            "rubric" | "centered" => self.emit_title(&title)?,
            other if admonition => {
                self.builder.note(Note::QuoteFlattened);
                let label = format!("{}{}:", other[..1].to_ascii_uppercase(), &other[1..]);
                self.builder.push_label(&label)?;
                let optioned = !options.is_empty()
                    && options
                        .iter()
                        .all(|(name, _)| ADMONITION_OPTIONS.contains(&name.as_str()));
                let split = if optioned { lead_end } else { end };
                let content = if argument.is_empty() {
                    region.sub(index + 1, split, minimum, None)
                } else {
                    region.sub(index, split, minimum, Some(argument))
                };
                self.blocks(content, depth)?;
                if optioned {
                    self.blocks(body.sub(content_lo, end, 0, None), depth)?;
                }
            }
            other if DOMAIN_DIRECTIVES.contains(&other) || other.contains(':') => {
                self.emit_title(argument)?;
                self.blocks(body.sub(content_lo, end, 0, None), depth)?;
            }
            other if CONTENT_DIRECTIVES.contains(&other) => {
                self.emit_title(argument)?;
                self.blocks(body.sub(content_lo, end, 0, None), depth)?;
            }
            other if DEFINITION_DIRECTIVES.contains(&other) => self.builder.note(Note::Definition),
            _ => self.builder.note(Note::Macro),
        }
        Ok(())
    }

    fn emit_title(&mut self, title: &str) -> Outcome {
        if title.is_empty() {
            return Ok(());
        }
        let mut runs = self.paragraph_runs(title);
        for run in &mut runs {
            run.style.bold = true;
        }
        self.builder.push_paragraph(runs)
    }
}

fn csv_character(text: &str) -> Option<char> {
    let lower = text.to_ascii_lowercase();
    match lower.as_str() {
        "tab" => return Some('\t'),
        "space" => return Some(' '),
        _ => {}
    }
    let hex = ["0x", "\\x", "x", "u+", "\\u", "u"]
        .iter()
        .find_map(|prefix| lower.strip_prefix(prefix))
        .or_else(|| lower.strip_prefix("&#x")?.strip_suffix(';'));
    let code = match hex {
        Some(digits) => u32::from_str_radix(digits, 16),
        None => lower.parse(),
    };
    let mut characters = text.chars();
    let single = characters.next().filter(|_| characters.next().is_none());
    code.ok()
        .and_then(char::from_u32)
        .or(single)
        .filter(|read| !read.is_control())
}

fn split_csv(line: &str, following: &mut &[&str], delimiter: char, quote: char) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut opened = false;
    let mut rest = line;
    loop {
        let mut characters = rest.chars().peekable();
        while let Some(character) = characters.next() {
            match character {
                mark if mark == quote && quoted && characters.next_if_eq(&quote).is_none() => {
                    quoted = false
                }
                mark if mark == quote && !quoted && current.is_empty() => {
                    quoted = true;
                    opened = true;
                }
                ' ' if !quoted && !opened && current.is_empty() => {}
                mark if mark == delimiter && !quoted => {
                    fields.push(std::mem::take(&mut current));
                    opened = false;
                }
                other if !quoted && current.is_empty() && other.is_whitespace() => {}
                other => current.push(other),
            }
        }
        if !quoted || quote == delimiter || quote.is_whitespace() {
            break;
        }
        let Some((value, used, after)) = quoted_remainder(following, delimiter, quote) else {
            break;
        };
        current.push_str(&value);
        quoted = false;
        *following = &following[used..];
        rest = after;
    }
    fields.push(current);
    #[cfg(test)]
    super::build::count_built(fields.len());
    fields
}
