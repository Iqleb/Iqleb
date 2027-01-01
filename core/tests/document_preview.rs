use crate::common;

use common::{convert_to, inspect, write_file};
use iqleb_core::rich_content::{
    inspect_pdf, PreviewBlock, PreviewBlockKind, MAX_PREVIEW_BLOCKS, MAX_PREVIEW_CHARS,
};
use iqleb_core::OutputFormat;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const MARKDOWN: &str = "# Title\n\
\n\
Intro text.\n\
\n\
- one\n  - nested\n\
\n\
> quoted\n\
\n\
```\ncode line\n```\n\
\n\
| a | b |\n|---|---|\n| 1 | 2 |\n";

fn blocks_of(path: &Path) -> Vec<PreviewBlock> {
    inspect(path)
        .document
        .expect("a document summary")
        .preview_blocks
}

fn kinds(blocks: &[PreviewBlock]) -> Vec<(PreviewBlockKind, Option<u8>, &str)> {
    blocks
        .iter()
        .map(|block| (block.kind, block.level, block.text.as_str()))
        .collect()
}

fn pdf_fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("pdf")
        .join(name)
}

#[test]
fn a_markdown_preview_keeps_headings_lists_quotes_code_and_tables() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "notes.md", MARKDOWN);

    assert_eq!(
        kinds(&blocks_of(&input)),
        [
            (PreviewBlockKind::Heading, Some(1), "Title"),
            (PreviewBlockKind::Paragraph, None, "Intro text."),
            (PreviewBlockKind::ListItem, Some(1), "one"),
            (PreviewBlockKind::ListItem, Some(2), "nested"),
            (PreviewBlockKind::Quote, None, "quoted"),
            (PreviewBlockKind::Code, None, "code line"),
            (PreviewBlockKind::TableRow, None, "a\tb"),
            (PreviewBlockKind::TableRow, None, "1\t2"),
        ]
    );
}

#[test]
fn a_docx_preview_keeps_heading_levels_in_reading_order() {
    let dir = tempfile::tempdir().unwrap();
    let markdown = write_file(dir.path(), "notes.md", "# Title\n\n## Part\n\nBody text.\n");
    let docx = convert_to(&markdown, OutputFormat::Docx);

    assert_eq!(
        kinds(&blocks_of(&docx)),
        [
            (PreviewBlockKind::Heading, Some(1), "Title"),
            (PreviewBlockKind::Heading, Some(2), "Part"),
            (PreviewBlockKind::Paragraph, None, "Body text."),
        ]
    );
}

#[test]
fn a_long_docx_preview_is_bounded_by_block_count() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::new();
    for i in 0..200 {
        writeln!(text, "Paragraph {i}.\n").unwrap();
    }
    let markdown = write_file(dir.path(), "long.md", text);
    let docx = convert_to(&markdown, OutputFormat::Docx);

    let blocks = blocks_of(&docx);
    assert_eq!(blocks.len(), MAX_PREVIEW_BLOCKS);
    assert_eq!(blocks[MAX_PREVIEW_BLOCKS - 1].text, "Paragraph 79.");
}

#[test]
fn a_wordy_markdown_preview_is_bounded_by_characters() {
    let dir = tempfile::tempdir().unwrap();
    let paragraph = "lorem ipsum ".repeat(500);
    let text = format!("{paragraph}\n\n").repeat(10);
    let input = write_file(dir.path(), "wordy.md", text);

    let blocks = blocks_of(&input);
    let chars: usize = blocks.iter().map(|block| block.text.chars().count()).sum();
    assert!(chars <= MAX_PREVIEW_CHARS, "{chars}");
    assert!(blocks.len() < 10);
    assert!(blocks.last().unwrap().text.ends_with('…'));
}

#[test]
fn a_pdf_preview_numbers_its_pages_and_marks_pages_without_text() {
    let text = inspect_pdf(&pdf_fixture("representative.pdf")).unwrap();
    assert!(!text.preview_blocks.is_empty());
    assert!(text
        .preview_blocks
        .iter()
        .all(|block| block.page == Some(1) && block.kind != PreviewBlockKind::ImagePage));
    assert!(text
        .preview_blocks
        .iter()
        .any(|block| block.text.contains("Hello PDF")));

    let scanned = inspect_pdf(&pdf_fixture("image-only.pdf")).unwrap();
    assert_eq!(
        scanned.preview_blocks,
        [PreviewBlock {
            kind: PreviewBlockKind::ImagePage,
            level: None,
            page: Some(1),
            text: String::new(),
        }]
    );
}

#[test]
fn preview_blocks_stay_out_of_the_inspection_json() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "notes.md", MARKDOWN);
    let json = serde_json::to_value(inspect(&input)).unwrap();

    assert!(json["document"].get("previewBlocks").is_none());
    assert!(json.get("noteDetails").is_none());
}

#[test]
fn a_markdown_preview_with_roles_says_whether_it_was_cut() {
    let dir = tempfile::tempdir().unwrap();
    let items = |count: usize| -> String { (0..count).map(|i| format!("- item {i}\n")).collect() };
    let whole = write_file(dir.path(), "whole.md", items(MAX_PREVIEW_BLOCKS));
    let cut = write_file(dir.path(), "cut.md", items(MAX_PREVIEW_BLOCKS + 1));

    for (input, truncated) in [(whole, false), (cut, true)] {
        let document = inspect(&input).document.expect("a document summary");
        assert_eq!(document.preview_blocks.len(), MAX_PREVIEW_BLOCKS);
        assert_eq!(
            document.preview_blocks[MAX_PREVIEW_BLOCKS - 1].kind,
            PreviewBlockKind::ListItem
        );
        assert_eq!(document.preview_truncated, truncated);
    }
}

fn paged_pdf(pages: usize) -> String {
    let kids: String = (0..pages)
        .map(|page| format!("{} 0 R ", 3 + 2 * page))
        .collect();
    let content = "BT /F1 10 Tf 1 0 0 1 72 700 Tm (A sentence.) Tj ET";
    let mut pdf = format!(
        "%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
         2 0 obj\n<< /Type /Pages /Kids [{kids}] /Count {pages} >>\nendobj\n"
    );
    for page in 0..pages {
        pdf.push_str(&format!(
            "{} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {} 0 R >>\nendobj\n\
             {} 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n",
            3 + 2 * page,
            4 + 2 * page,
            4 + 2 * page,
            content.len()
        ));
    }
    pdf.push_str("trailer << /Root 1 0 R >>\n%%EOF\n");
    pdf
}

#[test]
fn a_pdf_preview_says_whether_it_was_cut() {
    let dir = tempfile::tempdir().unwrap();
    for (pages, truncated) in [(1, false), (81, true)] {
        let input = write_file(dir.path(), &format!("{pages}.pdf"), paged_pdf(pages));
        let pdf = inspect_pdf(&input).unwrap();
        assert_eq!(pdf.preview_blocks.len(), pages.min(80));
        assert_eq!(pdf.preview_truncated, truncated);
    }
}
