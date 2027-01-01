use crate::common::packages::zip_part;
use iqleb_core::rich_content::{
    read_markdown, read_markdown_bytes, write_docx, write_markdown, DocumentBlock, HeadingLevel,
    TextDirection,
};

use super::markdown_support::{blocks, paragraph_text};

#[test]
fn unicode_combining_marks_and_rtl_direction_survive_round_trip() {
    let source = "مرحبا بالعالم 😀 café e\u{301}\n\nשלום עולם\n";
    let imported = read_markdown(source).expect("Unicode Markdown").document;
    let first = match &blocks(&imported)[0] {
        DocumentBlock::Paragraph(paragraph) => paragraph,
        _ => panic!("paragraph"),
    };
    assert_eq!(first.style.direction, TextDirection::RightToLeft);
    assert_eq!(
        first.runs[0].style.direction,
        Some(TextDirection::RightToLeft)
    );
    assert_eq!(paragraph_text(first), "مرحبا بالعالم 😀 café e\u{301}");

    let written = write_markdown(&imported).expect("write Unicode Markdown");
    assert!(written.diagnostics.is_empty());
    assert!(written.markdown.contains("مرحبا بالعالم 😀 café e\u{301}"));
    assert_eq!(
        read_markdown(&written.markdown)
            .expect("re-read Unicode Markdown")
            .document,
        imported
    );
}

#[test]
fn leading_byte_order_mark_is_skipped_for_headings_and_tables() {
    for (plain, with_mark) in [
        (
            "# Quarterly report\n\nSales rose in March.\n",
            "\u{feff}# Quarterly report\n\nSales rose in March.\n",
        ),
        (
            "| Item | Price |\n|---|---|\n| Tea | 3 |\n",
            "\u{feff}| Item | Price |\n|---|---|\n| Tea | 3 |\n",
        ),
    ] {
        let expected = read_markdown(plain).expect("plain Markdown").document;
        let from_str = read_markdown(with_mark).expect("BOM Markdown").document;
        let from_bytes = read_markdown_bytes(with_mark.as_bytes())
            .expect("BOM Markdown bytes")
            .document;
        assert_eq!(from_str, expected);
        assert_eq!(from_bytes, expected);
    }
    let heading = read_markdown_bytes("\u{feff}# Quarterly report\n".as_bytes())
        .expect("BOM heading")
        .document;
    assert!(matches!(
        &blocks(&heading)[0],
        DocumentBlock::Paragraph(paragraph)
            if paragraph.style.heading == Some(HeadingLevel::Level1)
                && paragraph.style.direction == TextDirection::LeftToRight
                && paragraph_text(paragraph) == "Quarterly report"
    ));
    let table =
        read_markdown_bytes("\u{feff}| Item | Price |\n|---|---|\n| Tea | 3 |\n".as_bytes())
            .expect("BOM table")
            .document;
    assert!(matches!(&blocks(&table)[0], DocumentBlock::Table(_)));
}

fn body_texts(source: &str) -> (Vec<String>, Vec<String>) {
    let document = read_markdown(source).expect("Markdown").document;
    let texts = blocks(&document)
        .iter()
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => Some(paragraph_text(paragraph)),
            _ => None,
        })
        .collect();
    let constructs = document
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.construct.clone())
        .collect();
    (texts, constructs)
}

#[test]
fn leading_front_matter_is_omitted_with_one_metadata_block_note() {
    let expected = vec!["Intro".to_string(), "Body.".to_string()];
    for source in [
        "---\ntitle: My Doc\nauthor: Me\n---\n\n# Intro\n\nBody.\n",
        "+++\ntitle = \"My Doc\"\n+++\n\n# Intro\n\nBody.\n",
        "---\ntitle: My Doc\n...\n\n# Intro\n\nBody.\n",
        "---\r\ntitle: My Doc\r\n---\r\n\r\n# Intro\r\n\r\nBody.\r\n",
        "\u{feff}---\ntitle: My Doc\n---\n\n# Intro\n\nBody.\n",
    ] {
        let (texts, constructs) = body_texts(source);
        assert_eq!(texts, expected, "{source:?}");
        assert_eq!(constructs, ["metadata block"], "{source:?}");
    }
    let (texts, constructs) = body_texts("---\ntitle: My Doc\n---\n");
    assert!(texts.is_empty());
    assert_eq!(constructs, ["metadata block"]);
}

#[test]
fn front_matter_only_at_the_start_and_only_when_closed() {
    for source in [
        "# Intro\n\n---\ntitle: My Doc\n---\n\nBody.\n",
        "\n---\ntitle: My Doc\n---\n\nBody.\n",
        "---\ntitle: My Doc\n\n# Intro\n",
        "---\n---\n\n# Intro\n",
    ] {
        let (_, constructs) = body_texts(source);
        assert!(
            !constructs.contains(&"metadata block".to_string()),
            "{source:?}"
        );
    }
}

#[test]
fn zero_width_no_break_space_does_not_set_right_to_left_direction() {
    let document = read_markdown("a\u{feff}b\n\n\u{2060}\u{feff}Sales rose\n")
        .expect("Markdown with U+FEFF")
        .document;
    for block in blocks(&document) {
        match block {
            DocumentBlock::Paragraph(paragraph) => {
                assert_eq!(paragraph.style.direction, TextDirection::LeftToRight);
            }
            _ => panic!("paragraph"),
        }
    }
}

#[test]
fn weak_and_nonspacing_characters_do_not_set_right_to_left_direction() {
    let directory = tempfile::tempdir().expect("test output directory");
    for (name, source, rtl) in [
        ("digit", "\u{661} Report", false),
        ("comma", "\u{60c} Report", false),
        ("mark", "\u{5b0}Report", false),
        ("latin", "1 Report", false),
        ("arabic", "\u{645}\u{631}\u{62d}\u{628}\u{627}", true),
        ("mark-then-arabic", "\u{5b0}\u{645}\u{631}", true),
        ("hebrew", "\u{5e9}\u{5dc}\u{5d5}\u{5dd}", true),
        ("arabic-question-mark", "\u{61f} Report", true),
        ("hebrew-maqaf", "\u{5be}Report", true),
        ("nko-digit", "\u{7c1} Report", true),
        ("nko-neutral-symbol", "\u{7f7} Report", false),
    ] {
        let document = read_markdown(source).expect("Markdown").document;
        let DocumentBlock::Paragraph(paragraph) = &blocks(&document)[0] else {
            panic!("paragraph");
        };
        assert_eq!(paragraph_text(paragraph), source, "{name}");
        let (direction, run_direction) = if rtl {
            (TextDirection::RightToLeft, Some(TextDirection::RightToLeft))
        } else {
            (TextDirection::LeftToRight, None)
        };
        assert_eq!(paragraph.style.direction, direction, "{name}");
        assert_eq!(paragraph.runs[0].style.direction, run_direction, "{name}");

        let output = directory.path().join(format!("{name}.docx"));
        write_docx(&document, &output).expect("DOCX write");
        let xml = zip_part(&output, "word/document.xml");
        assert_eq!(xml.contains("<w:bidi/>"), rtl, "{name}");
        assert_eq!(xml.contains("<w:rtl/>"), rtl, "{name}");
    }
}
