use std::fs::File;
use std::io::Read;
use std::path::Path;

use super::{Document, DocumentBlock, Paragraph, SimpleTable, PAGE_BREAK_MARKER};

const MAX_OUTPUT_BYTES: u64 = 64 * 1024 * 1024;
const MAX_HEADING_HASHES: usize = 6;
const MIN_FENCE: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkdownVerifyError {
    pub stage: &'static str,
    pub message: String,
}

fn fail(stage: &'static str, message: impl Into<String>) -> MarkdownVerifyError {
    MarkdownVerifyError {
        stage,
        message: message.into(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Heading(usize),
    Item,
    Code,
    Table,
    PageBreak,
    Paragraph,
}

impl Kind {
    fn label(self) -> String {
        match self {
            Self::Heading(level) => format!("heading level {level}"),
            Self::Item => "list item".to_owned(),
            Self::Code => "code block".to_owned(),
            Self::Table => "table".to_owned(),
            Self::PageBreak => "page break".to_owned(),
            Self::Paragraph => "paragraph".to_owned(),
        }
    }
}

struct Block {
    kind: Kind,
    texts: Vec<String>,
    row_cells: Vec<usize>,
}

impl Block {
    fn single(kind: Kind, text: String) -> Self {
        Self {
            kind,
            texts: vec![text],
            row_cells: Vec::new(),
        }
    }
}

pub fn verify_markdown_structure(
    document: &Document,
    markdown: &Path,
    reported_bytes: u64,
) -> Result<(), MarkdownVerifyError> {
    let file = File::open(markdown).map_err(|error| {
        fail(
            "encoding",
            format!("the output cannot be reopened: {error}"),
        )
    })?;
    let mut bytes = Vec::new();
    file.take(MAX_OUTPUT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| fail("encoding", format!("the output cannot be read: {error}")))?;
    if bytes.len() as u64 > MAX_OUTPUT_BYTES {
        return Err(fail("length", "the output exceeds the size limit"));
    }
    let text = std::str::from_utf8(&bytes).map_err(|error| {
        fail(
            "encoding",
            format!(
                "the output is not valid UTF-8 at byte {}",
                error.valid_up_to()
            ),
        )
    })?;
    if let Some(offset) = text.find('\0') {
        return Err(fail(
            "encoding",
            format!("the output contains a NUL byte at offset {offset}"),
        ));
    }
    if bytes.len() as u64 != reported_bytes {
        return Err(fail(
            "length",
            format!(
                "the staged output is {} bytes but the writer reported {reported_bytes}",
                bytes.len()
            ),
        ));
    }

    let found = significant(scan(text)?);
    let expected = significant(project(document));
    if found.len() != expected.len() {
        return Err(fail(
            "block-sequence",
            format!(
                "the output holds {} blocks but the document model projects {}; {}",
                found.len(),
                expected.len(),
                first_kind_difference(&found, &expected)
            ),
        ));
    }
    for (index, (found, expected)) in found.iter().zip(&expected).enumerate() {
        if found.kind != expected.kind {
            return Err(fail(
                "block-sequence",
                format!(
                    "block {} is a {} in the output but a {} in the document model",
                    index + 1,
                    found.kind.label(),
                    expected.kind.label()
                ),
            ));
        }
    }
    for (index, (found, expected)) in found.iter().zip(&expected).enumerate() {
        if found.row_cells != expected.row_cells {
            return Err(fail(
                "table-shape",
                format!(
                    "table at block {} has rows of {:?} cells in the output but {:?} in the document model",
                    index + 1,
                    found.row_cells,
                    expected.row_cells
                ),
            ));
        }
    }
    for (index, (found, expected)) in found.iter().zip(&expected).enumerate() {
        if found.texts != expected.texts {
            return Err(fail(
                "block-text",
                format!(
                    "the text of {} at block {} differs from the document model",
                    found.kind.label(),
                    index + 1
                ),
            ));
        }
    }
    Ok(())
}

fn first_kind_difference(found: &[Block], expected: &[Block]) -> String {
    let shared = found.len().min(expected.len());
    for index in 0..shared {
        if found[index].kind != expected[index].kind {
            return format!(
                "the first difference is block {}: {} in the output, {} in the document model",
                index + 1,
                found[index].kind.label(),
                expected[index].kind.label()
            );
        }
    }
    format!("the first {shared} blocks agree and the rest are extra or missing")
}

fn significant(blocks: Vec<Block>) -> Vec<Block> {
    blocks
        .into_iter()
        .filter(|block| block.kind != Kind::Paragraph || !block.texts[0].is_empty())
        .collect()
}

fn fingerprint(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).collect()
}

fn project(document: &Document) -> Vec<Block> {
    let mut blocks = Vec::new();
    for section in &document.sections {
        for block in &section.blocks {
            match block {
                DocumentBlock::Paragraph(paragraph) => blocks.push(project_paragraph(paragraph)),
                DocumentBlock::Table(table) => blocks.extend(project_table(table)),
                DocumentBlock::PageBreak => {
                    blocks.push(Block::single(Kind::PageBreak, String::new()))
                }
                DocumentBlock::Image(_) => {}
            }
        }
    }
    blocks
}

fn visible_text(paragraph: &Paragraph) -> String {
    paragraph
        .runs
        .iter()
        .filter(|run| run.image.is_none())
        .map(|run| run.text.as_str())
        .collect()
}

fn is_fenced(paragraph: &Paragraph) -> bool {
    if paragraph.style.heading.is_some() {
        return false;
    }
    let runs = || paragraph.runs.iter().filter(|run| run.image.is_none());
    let code_only = runs().all(|run| {
        run.text.is_empty() || (run.style.name.as_deref() == Some("code") && run.link.is_none())
    });
    if !code_only {
        return false;
    }
    let text: String = runs().map(|run| run.text.as_str()).collect();
    paragraph.style.code_block_language().is_some()
        || text.trim_end_matches(['\r', '\n']).contains(['\r', '\n'])
}

fn project_paragraph(paragraph: &Paragraph) -> Block {
    let text = fingerprint(&visible_text(paragraph));
    let kind = if is_fenced(paragraph) {
        Kind::Code
    } else if paragraph.list.is_some() {
        Kind::Item
    } else if let Some(level) = paragraph.style.heading {
        Kind::Heading(level.number().into())
    } else {
        Kind::Paragraph
    };
    Block::single(kind, text)
}

fn project_table(table: &SimpleTable) -> Option<Block> {
    if table.rows.first()?.cells.is_empty() {
        return None;
    }
    let mut texts = Vec::new();
    let mut row_cells = Vec::new();
    for row in &table.rows {
        row_cells.push(row.cells.len());
        for cell in &row.cells {
            let mut text = String::new();
            for paragraph in &cell.paragraphs {
                if let Some(item) = &paragraph.list {
                    text.push_str(&fingerprint(&item.marker));
                }
                text.push_str(&fingerprint(&visible_text(paragraph)));
            }
            texts.push(text);
        }
    }
    Some(Block {
        kind: Kind::Table,
        texts,
        row_cells,
    })
}

enum Open {
    Text { kind: Kind, buffer: String },
}

struct Fence {
    length: usize,
    buffer: String,
}

fn scan(text: &str) -> Result<Vec<Block>, MarkdownVerifyError> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut blocks = Vec::new();
    let mut open: Option<Open> = None;
    let mut fence: Option<Fence> = None;
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index];
        index += 1;
        let trimmed = line.trim_start_matches(' ');
        if let Some(current) = fence.as_mut() {
            let run = trimmed.chars().take_while(|c| *c == '`').count();
            if run >= current.length && trimmed[run..].trim().is_empty() {
                let done = fence.take().expect("open fence");
                blocks.push(Block::single(Kind::Code, fingerprint(&done.buffer)));
            } else {
                current.buffer.push_str(line);
                current.buffer.push('\n');
            }
            continue;
        }
        if trimmed.trim().is_empty() {
            close(&mut open, &mut blocks);
            continue;
        }
        if trimmed.trim_end() == PAGE_BREAK_MARKER {
            close(&mut open, &mut blocks);
            blocks.push(Block::single(Kind::PageBreak, String::new()));
            continue;
        }
        if let Some(length) = fence_opening(trimmed) {
            close(&mut open, &mut blocks);
            fence = Some(Fence {
                length,
                buffer: String::new(),
            });
            continue;
        }
        if trimmed.starts_with('|') && lines.get(index).is_some_and(|next| is_separator(next)) {
            close(&mut open, &mut blocks);
            let mut rows = vec![split_cells(trimmed)];
            let separator = split_cells(lines[index].trim_start_matches(' '));
            index += 1;
            if separator.len() != rows[0].len() {
                return Err(fail(
                    "table-shape",
                    format!(
                        "a table header has {} cells but its delimiter row has {}",
                        rows[0].len(),
                        separator.len()
                    ),
                ));
            }
            while let Some(next) = lines.get(index) {
                let next = next.trim_start_matches(' ');
                if !next.starts_with('|') {
                    break;
                }
                rows.push(split_cells(next));
                index += 1;
            }
            blocks.push(Block {
                kind: Kind::Table,
                row_cells: rows.iter().map(Vec::len).collect(),
                texts: rows
                    .iter()
                    .flatten()
                    .map(|cell| fingerprint(&inline_text(cell)))
                    .collect(),
            });
            continue;
        }
        if let Some((level, rest)) = heading(trimmed) {
            close(&mut open, &mut blocks);
            blocks.push(Block::single(
                Kind::Heading(level),
                fingerprint(&inline_text(rest)),
            ));
            continue;
        }
        if let Some(rest) = list_marker(trimmed) {
            close(&mut open, &mut blocks);
            if let Some(length) = fence_opening(rest.trim_start_matches(' ')) {
                fence = Some(Fence {
                    length,
                    buffer: String::new(),
                });
            } else {
                open = Some(Open::Text {
                    kind: Kind::Item,
                    buffer: rest.to_owned(),
                });
            }
            continue;
        }
        match open.as_mut() {
            Some(Open::Text { buffer, .. }) => {
                buffer.push('\n');
                buffer.push_str(trimmed);
            }
            None => {
                open = Some(Open::Text {
                    kind: Kind::Paragraph,
                    buffer: trimmed.to_owned(),
                })
            }
        }
    }
    if fence.is_some() {
        return Err(fail(
            "fences",
            "a fenced code block is opened and never closed",
        ));
    }
    close(&mut open, &mut blocks);
    Ok(blocks)
}

fn close(open: &mut Option<Open>, blocks: &mut Vec<Block>) {
    if let Some(Open::Text { kind, buffer }) = open.take() {
        blocks.push(Block::single(kind, fingerprint(&inline_text(&buffer))));
    }
}

fn fence_opening(line: &str) -> Option<usize> {
    let run = line.chars().take_while(|c| *c == '`').count();
    (run >= MIN_FENCE && !line[run..].contains('`')).then_some(run)
}

fn heading(line: &str) -> Option<(usize, &str)> {
    let hashes = line.chars().take_while(|c| *c == '#').count();
    if !(1..=MAX_HEADING_HASHES).contains(&hashes) {
        return None;
    }
    let rest = &line[hashes..];
    if rest.is_empty() {
        return Some((hashes, rest));
    }
    rest.strip_prefix(' ').map(|rest| (hashes, rest))
}

fn list_marker(line: &str) -> Option<&str> {
    let after = if let Some(rest) = line.strip_prefix('-') {
        rest
    } else {
        let digits = line.chars().take_while(char::is_ascii_digit).count();
        if !(1..=9).contains(&digits) {
            return None;
        }
        let rest = &line[digits..];
        rest.strip_prefix('.').or_else(|| rest.strip_prefix(')'))?
    };
    if after.is_empty() {
        return Some(after);
    }
    after.strip_prefix(' ')
}

fn is_separator(line: &str) -> bool {
    let line = line.trim_start_matches(' ').trim_end();
    line.starts_with('|')
        && line.contains('-')
        && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

fn split_cells(line: &str) -> Vec<String> {
    let body = line.trim_end();
    let body = body.strip_prefix('|').unwrap_or(body);
    let mut cells = Vec::new();
    let mut current = String::new();
    let mut characters = body.chars();
    while let Some(character) = characters.next() {
        match character {
            '\\' => {
                current.push(character);
                if let Some(next) = characters.next() {
                    current.push(next);
                }
            }
            '|' => cells.push(std::mem::take(&mut current)),
            other => current.push(other),
        }
    }
    if !current.trim().is_empty() {
        cells.push(current);
    }
    cells
}

fn inline_text(source: &str) -> String {
    let characters: Vec<char> = source.chars().collect();
    let mut output = String::new();
    let mut index = 0;
    while index < characters.len() {
        match characters[index] {
            '\\' => {
                if let Some(next) = characters.get(index + 1) {
                    output.push(*next);
                }
                index += 2;
            }
            '`' => {
                let run = run_length(&characters, index, '`');
                match closing_run(&characters, index + run, run) {
                    Some(end) => {
                        output.extend(&characters[index + run..end]);
                        index = end + run;
                    }
                    None => index += run,
                }
            }
            '&' => match numeric_entity_end(&characters, index) {
                Some(end) => index = end,
                None => {
                    output.push('&');
                    index += 1;
                }
            },
            '<' if starts_with(&characters, index, "<!---->") => index += "<!---->".len(),
            ']' if characters.get(index + 1) == Some(&'(') => {
                match link_end(&characters, index + 2) {
                    Some(end) => index = end,
                    None => index += 1,
                }
            }
            other => {
                output.push(other);
                index += 1;
            }
        }
    }
    output
}

fn starts_with(characters: &[char], index: usize, needle: &str) -> bool {
    needle
        .chars()
        .enumerate()
        .all(|(offset, c)| characters.get(index + offset) == Some(&c))
}

fn run_length(characters: &[char], start: usize, target: char) -> usize {
    characters[start..]
        .iter()
        .take_while(|c| **c == target)
        .count()
}

fn closing_run(characters: &[char], from: usize, length: usize) -> Option<usize> {
    let mut index = from;
    while index < characters.len() {
        if characters[index] == '`' {
            let run = run_length(characters, index, '`');
            if run == length {
                return Some(index);
            }
            index += run;
        } else {
            index += 1;
        }
    }
    None
}

fn numeric_entity_end(characters: &[char], start: usize) -> Option<usize> {
    if characters.get(start + 1) != Some(&'#') {
        return None;
    }
    let digits = characters[start + 2..]
        .iter()
        .take_while(|c| c.is_ascii_digit())
        .count();
    (digits > 0 && characters.get(start + 2 + digits) == Some(&';')).then_some(start + 3 + digits)
}

fn link_end(characters: &[char], start: usize) -> Option<usize> {
    let mut index = start;
    if characters.get(index) != Some(&'<') {
        return None;
    }
    while characters.get(index) != Some(&'>') {
        characters.get(index)?;
        index += 1;
    }
    index += 1;
    if characters.get(index) == Some(&' ') && characters.get(index + 1) == Some(&'"') {
        index += 2;
        loop {
            match characters.get(index)? {
                '\\' => index += 2,
                '"' => break,
                _ => index += 1,
            }
        }
        index += 1;
    }
    (characters.get(index) == Some(&')')).then_some(index + 1)
}
