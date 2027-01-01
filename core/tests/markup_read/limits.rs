use super::support::*;
use iqleb_core::rich_content::{MarkupReadError, MarkupSyntax, MAX_MARKUP_INPUT_BYTES};

fn is_limit(error: &MarkupReadError, resource: &str) -> bool {
    matches!(error, MarkupReadError::LimitExceeded { resource: found, .. } if *found == resource)
}

#[test]
fn deeply_nested_asciidoc_blocks_are_refused() {
    let mut text = String::new();
    for depth in 0..40 {
        text.push_str(&"=".repeat(4 + depth));
        text.push('\n');
    }
    text.push_str("deep\n");
    let error = refused(&text, MarkupSyntax::AsciiDoc);
    assert!(is_limit(&error, "nesting depth"), "{error:?}");
    assert_eq!(error.kind(), "limit-exceeded");
}

#[test]
fn deeply_indented_rst_quotes_are_refused() {
    let mut text = String::new();
    for depth in 1..=40 {
        text.push_str(&" ".repeat(depth));
        text.push_str("quoted\n\n");
    }
    let error = refused(&text, MarkupSyntax::Rst);
    assert!(is_limit(&error, "nesting depth"), "{error:?}");
}

#[test]
fn deeply_nested_rst_lists_are_refused() {
    let text = format!("{}x\n", "- ".repeat(100));
    let error = refused(&text, MarkupSyntax::Rst);
    assert!(is_limit(&error, "nesting depth"), "{error:?}");
}

#[test]
fn shallow_nesting_below_the_limit_is_read() {
    let text = format!("{}x\n", "- ".repeat(10));
    assert_eq!(block_count(&rst(&text)), 1);
}

#[test]
fn too_many_blocks_are_refused() {
    let text = "a\n\n".repeat(200_001);
    for syntax in [MarkupSyntax::AsciiDoc, MarkupSyntax::Rst] {
        let error = refused(&text, syntax);
        assert!(is_limit(&error, "block count"), "{error:?}");
    }
}

#[test]
fn too_much_text_is_refused() {
    let text = "a".repeat(9 * 1024 * 1024);
    for syntax in [MarkupSyntax::AsciiDoc, MarkupSyntax::Rst] {
        let error = refused(&text, syntax);
        assert!(is_limit(&error, "text bytes"), "{error:?}");
    }
}

#[test]
fn oversized_input_is_refused_before_parsing() {
    let text = "a".repeat(MAX_MARKUP_INPUT_BYTES + 1);
    let error = refused(&text, MarkupSyntax::Rst);
    assert!(
        matches!(error, MarkupReadError::InputTooLarge { .. }),
        "{error:?}"
    );
}

#[test]
fn quadratic_inline_scans_are_cut_off() {
    let text = "*a ".repeat(200_000);
    for syntax in [MarkupSyntax::AsciiDoc, MarkupSyntax::Rst] {
        let error = refused(&text, syntax);
        assert!(is_limit(&error, "inline scan work"), "{error:?}");
    }
}

#[test]
fn unbalanced_markup_is_literal_text() {
    assert_eq!(
        plain(&adoc("a *b _c `d {e <<f [g\n")),
        "a *b _c `d {e <<f [g"
    );
    assert_eq!(
        plain(&rst("a *b **c `d ``e |f [g\n")),
        "a *b **c `d ``e |f [g"
    );
}
