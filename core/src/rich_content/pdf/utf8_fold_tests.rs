use super::test_support::*;
use super::*;

fn octal(text: &str) -> String {
    text.bytes().map(|byte| format!("\\{byte:03o}")).collect()
}

fn read_as_utf8(text: &str) -> [Vec<String>; 2] {
    let escaped = octal(text);
    [
        format!("BT 72 600 Td ({escaped}) Tj ET"),
        format!("BT /F9 12 Tf 72 600 Td ({escaped}) Tj ET"),
    ]
    .map(|content| {
        let data = font_pdf(&content, &[SYMBOL_FONT]);
        let report = parse_pdf(&data, &ProcessingLimits::default(), &WorkControl::default())
            .expect("text read as UTF-8 converts");
        page_order(&report, 0)
    })
}

#[test]
fn utf8_presentation_forms_convert_like_base_letters() {
    let shaped = read_as_utf8("\u{FEE3}\u{FEAE}\u{FE92}\u{FE8E}\u{FEFB}");
    assert_eq!(
        shaped,
        read_as_utf8("\u{0645}\u{0631}\u{0628}\u{0627}\u{0644}\u{0627}")
    );
    assert!(!shaped
        .concat()
        .concat()
        .chars()
        .any(|c| ('\u{FB50}'..='\u{FEFF}').contains(&c)));
}

#[test]
fn utf8_other_characters_stay_untouched() {
    for text in read_as_utf8("x1 \u{05D0}\u{FB2A} \u{0645}\u{0631}") {
        let text = text.concat();
        for expected in ['x', '1', '\u{05D0}', '\u{FB2A}', '\u{0645}', '\u{0631}'] {
            assert!(text.contains(expected), "{expected:?} in {text}");
        }
    }
}
