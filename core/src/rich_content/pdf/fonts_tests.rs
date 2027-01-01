use super::test_support::*;
use super::*;

const SYMBOL_CONTENT: &str = "BT /F1 24 Tf 72 700 Td (Filter size: 5 ) Tj /F2 24 Tf (m) Tj /F1 24 Tf (m) Tj ET\nBT /F2 24 Tf 72 650 Td (a) Tj /F1 24 Tf ( = 0.05) Tj ET\nBT /F3 24 Tf 72 600 Td (4) Tj /F1 24 Tf ( Approved) Tj ET";

const ZAPF_FONT: &str = "<< /Type /Font /Subtype /Type1 /BaseFont /ZapfDingbats >>";

#[test]
fn symbol_and_zapf_dingbats_text_converts() {
    let data = font_pdf(
        SYMBOL_CONTENT,
        &[HELVETICA_WIN_ANSI, SYMBOL_FONT, ZAPF_FONT],
    );
    let text = converts(&data);
    for expected in [
        "Filter size: 5 \u{3bc}m",
        "\u{3b1} = 0.05",
        "\u{2714} Approved",
    ] {
        assert!(text.contains(expected), "{expected} in {text}");
    }
}

#[test]
fn symbol_bytes_above_ascii_and_subset_names_decode() {
    let data = font_pdf(
        "BT /F1 24 Tf 72 600 Td (\\261\\245) Tj ET",
        &["<< /Type /Font /Subtype /Type1 /BaseFont /ABCDEF+Symbol,Bold >>"],
    );
    assert!(converts(&data).contains("\u{b1}\u{221e}"));
}

#[test]
fn symbolic_font_with_an_encoding_still_refuses() {
    let data = font_pdf(
        "BT /F1 24 Tf 72 600 Td (a) Tj ET",
        &["<< /Type /Font /Subtype /Type1 /BaseFont /Symbol /Encoding /WinAnsiEncoding >>"],
    );
    assert!(refusal(&data).contains("Symbol"));
}

#[test]
fn to_unicode_font_refuses() {
    let data = font_pdf(
        "BT /F1 24 Tf 72 600 Td (abc) Tj ET",
        &["<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /ToUnicode 9 0 R >>"],
    );
    assert!(refusal(&data).contains("Helvetica"));
}

#[test]
fn type0_and_unlisted_named_encodings_refuse() {
    let type0 = font_pdf(
        "BT /F1 24 Tf 72 600 Td (abc) Tj ET",
        &["<< /Type /Font /Subtype /Type0 /BaseFont /Arial /Encoding /Identity-H >>"],
    );
    assert!(refusal(&type0).contains("Arial"));
    let named = font_pdf(
        "BT /F1 24 Tf 72 600 Td (abc) Tj ET",
        &["<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /MacExpertEncoding >>"],
    );
    assert!(refusal(&named).contains("Helvetica"));
}

#[test]
fn unused_undecoded_font_does_not_refuse() {
    let data = font_pdf(
        "BT /F1 24 Tf 72 600 Td (Plain) Tj ET",
        &[HELVETICA_WIN_ANSI, SYMBOL_FONT],
    );
    assert!(converts(&data).contains("Plain"));
}

#[test]
fn standard_latin_fonts_still_convert() {
    for font in [
        HELVETICA_WIN_ANSI,
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
        "<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman /Encoding /MacRomanEncoding >>",
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding << /Type /Encoding /BaseEncoding /WinAnsiEncoding >> >>",
    ] {
        let data = font_pdf("BT /F1 24 Tf 72 600 Td (Plain) Tj ET", &[font]);
        assert!(converts(&data).contains("Plain"), "{font}");
    }
}

#[test]
fn text_before_any_font_or_with_unlisted_font_keeps_converting() {
    let before = font_pdf("BT 72 600 Td (Early) Tj ET", &[SYMBOL_FONT]);
    assert!(converts(&before).contains("Early"));
    let missing = font_pdf("BT /F9 24 Tf 72 600 Td (Lost) Tj ET", &[SYMBOL_FONT]);
    assert!(converts(&missing).contains("Lost"));
}

#[test]
fn inspect_shows_the_decoded_text() {
    let data = font_pdf(
        SYMBOL_CONTENT,
        &[HELVETICA_WIN_ANSI, SYMBOL_FONT, ZAPF_FONT],
    );
    let directory = tempfile::tempdir().expect("temp dir");
    let path = directory.path().join("symbol.pdf");
    std::fs::write(&path, data).expect("write pdf");
    let inspection = inspect_pdf(&path).expect("inspect decodes");
    let preview = format!("{inspection:?}");
    assert!(
        preview.contains("5 \u{3bc}m") && preview.contains("\u{2714}"),
        "{preview}"
    );
}

fn win_ansi_page(key: &str, operand: &str) -> Vec<u8> {
    let content = format!("BT /{operand} 12 Tf 72 700 Td (caf\\303\\251) Tj ET");
    let data = font_pdf(&content, &[HELVETICA_WIN_ANSI]);
    String::from_utf8(data)
        .expect("ascii fixture")
        .replace("/F1 5 0 R", &format!("/{key} 5 0 R"))
        .into_bytes()
}

#[test]
fn escaped_font_names_match_in_either_direction() {
    for (key, operand) in [
        ("F1", "F#31"),
        ("F#31", "F1"),
        ("F#31", "F#31"),
        ("A#2FB", "A#2fB"),
        ("F#00", "F#00"),
    ] {
        let text = converts(&win_ansi_page(key, operand));
        assert!(text.contains("cafÃ©"), "{key} {operand}: {text}");
    }
}

#[test]
fn escaped_font_name_reaches_the_undecoded_font_check() {
    let differences = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding << /Type /Encoding /Differences [97 /x] >> >>";
    for (key, operand) in [("F1", "F#31"), ("F#31", "F1"), ("F#31", "F#31")] {
        let content = format!("BT /{operand} 12 Tf 72 700 Td (a) Tj ET");
        let data = String::from_utf8(font_pdf(&content, &[differences]))
            .expect("ascii fixture")
            .replace("/F1 5 0 R", &format!("/{key} 5 0 R"))
            .into_bytes();
        assert!(refusal(&data).contains("/Differences"), "{key} {operand}");
    }
}

#[test]
fn many_escaped_font_selections_stay_bounded() {
    let content = "BT /F#31 12 Tf 72 700 Td (caf\\303\\251) Tj ET\n".repeat(20_000);
    let text = converts(&font_pdf(&content, &[HELVETICA_WIN_ANSI]));
    assert!(text.contains("cafÃ©"));
}

#[test]
fn malformed_font_name_escapes_keep_their_raw_behaviour() {
    for operand in ["F#", "F#4", "F#zz"] {
        let text = converts(&win_ansi_page("F1", operand));
        assert!(text.contains("café"), "{operand}: {text}");
    }
    for key in ["F#", "F#4", "F#zz"] {
        let result = document_text(&win_ansi_page(key, "F1"), &ProcessingLimits::default());
        assert!(result.is_err(), "{key}");
    }
}

#[test]
fn font_resource_dictionary_is_parsed_once_however_many_fonts_are_used() {
    const FONTS: usize = 20_000;
    let content = (0..FONTS)
        .map(|index| format!("BT /F{index} 12 Tf 72 700 Td (x) Tj ET\n"))
        .collect::<String>();
    let names = (0..FONTS)
        .map(|index| format!("/F{index} 5 0 R"))
        .collect::<Vec<_>>()
        .join(" ");
    let data = String::from_utf8(font_pdf(&content, &[HELVETICA_WIN_ANSI]))
        .expect("ascii fixture")
        .replace("/F1 5 0 R", &names)
        .into_bytes();
    FONT_ENTRY_PARSES.set(0);
    assert!(converts(&data).contains('x'));
    assert!(FONT_ENTRY_PARSES.get() <= 2);
}
