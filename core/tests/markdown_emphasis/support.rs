use super::super::markdown_support::blocks;
use iqleb_core::rich_content::{read_markdown, write_markdown, Document, DocumentBlock, Run};

pub(super) type StyledWords = Vec<(String, bool, bool)>;

pub(super) fn styled_words(runs: &[Run]) -> StyledWords {
    let mut words: StyledWords = Vec::new();
    for run in runs {
        match words.last_mut() {
            Some(last) if last.1 == run.style.bold && last.2 == run.style.italic => {
                last.0.push_str(&run.text)
            }
            _ => words.push((run.text.clone(), run.style.bold, run.style.italic)),
        }
    }
    words
}

pub(super) fn reread_words(document: &Document) -> StyledWords {
    let reread = read_markdown(&write_markdown(document).expect("write").markdown)
        .expect("re-read")
        .document;
    match &blocks(&reread)[0] {
        DocumentBlock::Paragraph(paragraph) => styled_words(&paragraph.runs),
        DocumentBlock::Table(table) => styled_words(&table.rows[0].cells[0].paragraphs[0].runs),
        other => panic!("unexpected block {other:?}"),
    }
}
