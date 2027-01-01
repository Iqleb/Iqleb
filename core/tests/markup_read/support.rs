pub use crate::common::rich::diagnostic;
use iqleb_core::rich_content::{
    read_markup, write_markdown, write_plain_text, Document, DocumentBlock, MarkupReadError,
    MarkupSyntax,
};

pub fn adoc(text: &str) -> Document {
    read_markup(text, MarkupSyntax::AsciiDoc).unwrap().document
}

pub fn rst(text: &str) -> Document {
    read_markup(text, MarkupSyntax::Rst).unwrap().document
}

pub fn refused(text: &str, syntax: MarkupSyntax) -> MarkupReadError {
    read_markup(text, syntax).unwrap_err()
}

pub fn plain(document: &Document) -> String {
    write_plain_text(document)
        .unwrap()
        .text
        .trim_end()
        .to_owned()
}

pub fn markdown(document: &Document) -> String {
    write_markdown(document)
        .unwrap()
        .markdown
        .trim_end()
        .to_owned()
}

pub fn count_of(document: &Document, construct: &str) -> usize {
    let message = &diagnostic(document, construct)
        .unwrap_or_else(|| panic!("no {construct} diagnostic in {:?}", document.diagnostics))
        .message;
    message
        .rsplit(' ')
        .next()
        .and_then(|tail| tail.trim_end_matches('.').parse().ok())
        .unwrap_or_else(|| panic!("no count in {message}"))
}

pub fn block_count(document: &Document) -> usize {
    document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .filter(|block| !matches!(block, DocumentBlock::PageBreak))
        .count()
}
