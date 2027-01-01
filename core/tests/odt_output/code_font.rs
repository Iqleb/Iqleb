use iqleb_core::rich_content::{DocumentBlock, Paragraph, TextStyle};

use super::support::{document, styled, written, Package};

fn content(style: TextStyle) -> String {
    let report = written(&document(vec![DocumentBlock::Paragraph(Paragraph {
        runs: vec![styled("ls -la", style)],
        ..Paragraph::default()
    })]));
    Package::open(&report.bytes).text("content.xml")
}

fn code(font_family: Option<&str>) -> TextStyle {
    TextStyle {
        name: Some("code".to_owned()),
        font_family: font_family.map(str::to_owned),
        ..TextStyle::default()
    }
}

#[test]
fn a_code_run_is_written_monospace() {
    let content = content(code(None));
    assert!(content.contains("<style:text-properties fo:font-family=\"Courier New\"/>"));
    assert!(content.contains("<text:span text:style-name=\"T1\">ls -la</text:span>"));
}

#[test]
fn a_code_run_keeps_its_own_font() {
    let content = content(code(Some("Consolas")));
    assert!(content.contains("fo:font-family=\"Consolas\""));
    assert!(!content.contains("Courier New"));
}
