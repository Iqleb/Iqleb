use crate::common::rich::paragraph_texts;
use iqleb_core::rich_content::read_markdown;

const CHARACTERS: [&str; 4] = ["a", "\u{e9}", "\u{6f22}", "\u{1f600}"];
const NUMERIC: [&str; 3] = ["&#1;", "&#x1;", "&#X0001;"];
const NAMED: [&str; 2] = ["&amp;", "&eacute;"];

fn arrangements(character: &str, reference: &str) -> [(String, usize); 3] {
    [
        (format!("{reference}{character}{character}"), 1),
        (format!("{character}{reference}{character}"), 2),
        (format!("{character}{character}{reference}"), 3),
    ]
}

fn control_warning_message(source: &str) -> String {
    let report = read_markdown(source).unwrap_or_else(|error| panic!("{source:?}: {error:?}"));
    report
        .document
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.construct == "control character U+0001")
        .unwrap_or_else(|| panic!("{source:?}: no control character warning"))
        .message
        .clone()
}

#[test]
fn a_numeric_reference_after_accented_text_in_a_raw_html_block_converts() {
    let report = read_markdown("<p>\u{e9}\u{e9}&#1;</p>\n").expect("reads");
    assert_eq!(paragraph_texts(&report.document), ["\u{e9}\u{e9}"]);
}

#[test]
fn a_raw_html_block_reference_reports_the_column_below_its_decoded_offset() {
    for (character, column) in [("a", 3), ("\u{e9}", 4), ("\u{6f22}", 5), ("\u{1f600}", 5)] {
        let message = control_warning_message(&format!("<p>{character}{character}&#1;</p>\n"));
        let expected = format!("line 1, column {column}");
        assert!(message.contains(&expected), "{character:?}: {message}");
    }
}

#[test]
fn numeric_references_after_multibyte_text_in_raw_html_blocks_convert() {
    for character in CHARACTERS {
        for reference in NUMERIC {
            for (inner, _) in arrangements(character, reference) {
                for source in [
                    format!("<p>{inner}</p>\n"),
                    format!("<p>{inner}</p>"),
                    format!("x\n\n<div>{inner}</div>\n\ny\n"),
                    format!("<p>{inner}\n"),
                ] {
                    let message = control_warning_message(&source);
                    assert!(message.contains("1 occurrence"), "{source:?}: {message}");
                }
            }
        }
    }
}

#[test]
fn named_references_after_multibyte_text_in_raw_html_blocks_keep_their_characters() {
    for character in CHARACTERS {
        for (reference, decoded) in [("&amp;", "&"), ("&eacute;", "\u{e9}")] {
            for (inner, _) in arrangements(character, reference) {
                let expected = inner.replace(reference, decoded);
                for source in [format!("<p>{inner}</p>\n"), format!("<p>{inner}</p>")] {
                    let report = read_markdown(&source).expect("reads");
                    assert_eq!(paragraph_texts(&report.document), [expected.as_str()]);
                }
            }
        }
    }
}

#[test]
fn numeric_references_after_multibyte_text_outside_html_report_their_column() {
    for character in CHARACTERS {
        for reference in NUMERIC {
            for (text, column) in arrangements(character, reference) {
                for source in [format!("{text}\n"), text.clone(), format!("# {text}\n")] {
                    let columns = if source.starts_with('#') {
                        column + 2
                    } else {
                        column
                    };
                    let message = control_warning_message(&source);
                    let expected = format!("line 1, column {columns}");
                    assert!(message.contains(&expected), "{source:?}: {message}");
                }
            }
        }
    }
}

#[test]
fn named_references_after_multibyte_text_outside_html_convert() {
    for character in CHARACTERS {
        for reference in NAMED {
            for (text, _) in arrangements(character, reference) {
                for source in [format!("{text}\n"), text.clone()] {
                    read_markdown(&source).expect("reads");
                }
            }
        }
    }
}

#[test]
fn a_reference_after_removed_raw_characters_reports_its_column_in_the_cleaned_text() {
    for character in CHARACTERS {
        let message = control_warning_message(&format!("\u{2}\u{2}\u{2}{character}&#1;\n"));
        assert!(
            message.contains("line 1, column 2"),
            "{character:?}: {message}"
        );
    }
}
