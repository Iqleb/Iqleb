use memchr::memmem;

use super::super::{DocumentBlock, Paragraph};
use super::mime::Text;

pub(super) fn is_named(text: &Text) -> bool {
    let bytes: Vec<u8> = text.bytes.iter().copied().filter(|&b| b != 0).collect();
    memmem::find(&bytes, b"PGP").is_some()
}

pub(super) fn shows_message(blocks: &[DocumentBlock]) -> bool {
    blocks.iter().any(|block| match block {
        DocumentBlock::Paragraph(paragraph) => opens_message(paragraph),
        DocumentBlock::Table(table) => table
            .rows
            .iter()
            .flat_map(|row| &row.cells)
            .flat_map(|cell| &cell.paragraphs)
            .any(opens_message),
        _ => false,
    })
}

fn opens_message(paragraph: &Paragraph) -> bool {
    let text: String = paragraph.runs.iter().map(|run| run.text.as_str()).collect();
    text.split('\n').any(|line| {
        line.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
            .strip_prefix("-----BEGIN PGP MESSAGE")
            .and_then(|rest| rest.strip_suffix("-----"))
            .is_some_and(|part| part.is_empty() || part.starts_with(", PART "))
    })
}
