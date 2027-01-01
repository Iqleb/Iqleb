use super::test_support::*;

const FONT: &str = "<< /Type /Font /Subtype /Type1 /BaseFont /KNEUFH+CMR10 /ToUnicode 6 0 R >>";

fn pdf(content: &str, map: &str) -> Vec<u8> {
    font_pdf(
        &format!("BT /F1 12 Tf 72 700 Td ({content}) Tj ET"),
        &[FONT, &cmap(ONE_BYTE_CODES, map)],
    )
}

fn mapping(units: &[&str]) -> String {
    let rows = units
        .iter()
        .enumerate()
        .map(|(index, hex)| format!("<{:02X}> <{hex}>", index + 1))
        .collect::<Vec<_>>()
        .join("\n");
    format!("{} beginbfchar\n{rows}\nendbfchar", units.len())
}

#[test]
fn presentation_forms_convert_like_base_letters() {
    let shaped = pdf(
        "\\001\\002\\003\\004",
        &mapping(&["FEE3", "FEAE", "FE92", "FE8E"]),
    );
    let base = pdf(
        "\\001\\002\\003\\004",
        &mapping(&["0645", "0631", "0628", "0627"]),
    );
    let text = converts(&shaped);
    assert_eq!(text, converts(&base));
    assert!(!text.chars().any(|c| ('\u{FE70}'..='\u{FEFF}').contains(&c)));
}

#[test]
fn lam_alef_ligature_converts_to_two_base_letters() {
    let shaped = pdf("\\001", &mapping(&["FEFB"]));
    let base = pdf("\\001", &mapping(&["06440627"]));
    let text = converts(&shaped);
    assert_eq!(text, converts(&base));
    assert!(text.contains('\u{0644}') && text.contains('\u{0627}'));
}

#[test]
fn other_characters_stay_untouched() {
    let text = converts(&pdf(
        "\\001\\002\\003\\004\\005",
        &mapping(&["0078", "0031", "05D0", "FB2A", "0645"]),
    ));
    for expected in ['x', '1', '\u{05D0}', '\u{FB2A}', '\u{0645}'] {
        assert!(text.contains(expected), "{expected:?} in {text}");
    }
}

#[test]
fn a_ligature_glyph_keeps_its_letters_in_logical_order_in_a_right_to_left_line() {
    let folded = converts(&pdf("\\001\\002\\003", &mapping(&["FEE3", "FEFB", "FE8E"])));
    let base = converts(&pdf(
        "\\001\\002\\003",
        &mapping(&["0645", "06440627", "0627"]),
    ));
    assert!(
        folded.contains("\u{0627}\u{0644}\u{0627}\u{0645}"),
        "{folded}"
    );
    assert!(base.contains("\u{0627}\u{0644}\u{0627}\u{0645}"), "{base}");
}

#[test]
fn a_latin_ligature_entry_keeps_its_order() {
    let text = converts(&pdf("\\001\\002", &mapping(&["00660069", "0078"])));
    assert!(text.contains("fix"), "{text}");
}

#[test]
fn a_whole_phrase_glyph_keeps_its_words_in_logical_order() {
    let text = converts(&pdf("\\001", &mapping(&["FDFA"])));
    assert!(
        text.contains("\u{0635}\u{0644}\u{0649} \u{0627}\u{0644}\u{0644}\u{0647} \u{0639}\u{0644}\u{064A}\u{0647} \u{0648}\u{0633}\u{0644}\u{0645}"),
        "{text}"
    );
    assert!(!text.contains('\u{FDFA}'), "{text}");
}
