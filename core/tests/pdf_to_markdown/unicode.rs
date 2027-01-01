use super::support::{convert_to_markdown, paragraph_texts, reopened, text_page, write_pdf};
use crate::pdf_to_docx_support::{sorted_characters, ARABIC, HEBREW, MIXED};

#[test]
fn arabic_hebrew_and_mixed_scripts_reopen_with_the_same_text() {
    let directory = tempfile::tempdir().unwrap();
    let page = text_page(&[ARABIC, HEBREW, MIXED]);
    let source = write_pdf(&directory, "scripts.pdf", &[page]);
    let (_, markdown, destination) = convert_to_markdown(&source, &directory).unwrap();

    let texts = paragraph_texts(&reopened(&destination));
    assert_eq!(texts.len(), 3, "{markdown}");
    for (text, expected) in texts.iter().zip([ARABIC, HEBREW, MIXED]) {
        assert_eq!(
            sorted_characters(text),
            sorted_characters(expected),
            "{markdown}"
        );
    }
}
