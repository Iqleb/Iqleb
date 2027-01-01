use super::test_support::*;

#[test]
fn win_ansi_accents_euro_and_curly_quotes_decode() {
    let accents = decoded("/WinAnsiEncoding", "caf\\351 na\\357ve r\\351sum\\351");
    assert!(accents.contains("café naïve résumé"), "{accents}");
    let euro = decoded("/WinAnsiEncoding", "Price: 5 \\200 \\223quoted\\224");
    assert!(euro.contains("Price: 5 € “quoted”"), "{euro}");
}

#[test]
fn win_ansi_code_0xad_reads_as_the_hyphen() {
    let text = decoded("/WinAnsiEncoding", "co\\255op well\\255known");
    assert!(text.contains("co-op well-known"), "{text}");
    assert!(!text.contains('\u{AD}'), "{text}");
}

#[test]
fn win_ansi_code_0xa0_reads_as_a_space() {
    let text = decoded("/WinAnsiEncoding", "a\\240b");
    assert!(text.contains("a b") && !text.contains('\u{A0}'), "{text}");
}

#[test]
fn mac_roman_code_0xca_reads_as_a_space() {
    let text = decoded("/MacRomanEncoding", "a\\312b");
    assert!(text.contains("a b") && !text.contains('\u{A0}'), "{text}");
}

#[test]
fn soft_hyphen_named_in_differences_is_refused_not_read_as_a_hyphen() {
    let font = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding << /Type /Encoding /BaseEncoding /WinAnsiEncoding /Differences [173 /sfthyphen] >> >>";
    let message = refusal(&font_pdf(
        "BT /F1 12 Tf 72 700 Td (co\\255op) Tj ET",
        &[font],
    ));
    assert!(message.contains("/Differences"), "{message}");
}

#[test]
fn win_ansi_and_mac_roman_neighbours_of_the_changed_codes_keep_their_mapping() {
    let win = decoded("/WinAnsiEncoding", "\\241\\254\\256");
    assert!(win.contains("\u{A1}\u{AC}\u{AE}"), "{win}");
    let mac = decoded("/MacRomanEncoding", "\\311\\313\\255");
    assert!(mac.contains("\u{2026}\u{C0}\u{2260}"), "{mac}");
}

#[test]
fn utf8_byte_pair_in_a_win_ansi_font_reads_as_win_ansi() {
    let text = decoded("/WinAnsiEncoding", "caf\\303\\251");
    assert!(text.contains("cafÃ©") && !text.contains("café"), "{text}");
}

#[test]
fn mac_roman_standard_and_pdf_doc_tables_decode() {
    assert!(decoded("/MacRomanEncoding", "caf\\216 \\322q\\323").contains("café “q”"));
    assert!(decoded("/StandardEncoding", "\\341 \\252q").contains("Æ “q"));
    assert!(decoded("/PDFDocEncoding", "\\200 \\240").contains("• €"));
    let base = "<< /Type /Encoding /BaseEncoding /MacRomanEncoding >>";
    assert!(decoded(base, "caf\\216").contains("café"));
}

#[test]
fn undefined_code_in_a_table_refuses_naming_font_and_encoding() {
    let content = "BT /F1 12 Tf 72 700 Td (a\\201) Tj ET";
    let message = refusal(&font_pdf(content, &[&encoded_font("/StandardEncoding")]));
    assert!(
        message.contains("Helvetica") && message.contains("StandardEncoding"),
        "{message}"
    );
}

#[test]
fn win_ansi_unused_codes_read_as_the_bullet() {
    for code in ["\\177", "\\201", "\\215", "\\217", "\\220", "\\235"] {
        let text = decoded("/WinAnsiEncoding", &format!("Item {code} one"));
        assert!(text.contains("Item \u{2022} one"), "{code}: {text}");
    }
}

#[test]
fn unused_codes_without_a_meaning_refuse_naming_font_and_encoding() {
    for (encoding, code) in [
        ("/MacRomanEncoding", "\\177"),
        ("/MacRomanEncoding", "\\360"),
        ("/StandardEncoding", "\\177"),
        ("/PDFDocEncoding", "\\177"),
        ("/PDFDocEncoding", "\\237"),
    ] {
        let content = format!("BT /F1 12 Tf 72 700 Td (a{code}) Tj ET");
        let message = refusal(&font_pdf(&content, &[&encoded_font(encoding)]));
        assert!(
            message.contains("Helvetica") && message.contains(&encoding[1..]),
            "{encoding} {code}: {message}"
        );
    }
}

#[test]
fn refusals_for_undecodable_fonts_name_the_encoding() {
    let differences = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding << /Type /Encoding /BaseEncoding /WinAnsiEncoding /Differences [97 /x] >> >>";
    let message = refusal(&font_pdf(
        "BT /F1 12 Tf 72 700 Td (a) Tj ET",
        &[differences],
    ));
    assert!(
        message.contains("Helvetica") && message.contains("/Differences"),
        "{message}"
    );
}

#[test]
fn standard_font_without_an_encoding_reads_standard_encoding() {
    let pair = bare("Helvetica", "caf\\303\\251");
    assert!(
        pair.contains("caf\u{2c6}'") && !pair.contains("café"),
        "{pair}"
    );
    assert!(bare("Helvetica", "caf\\351").contains("cafØ"));
}

#[test]
fn standard_font_variants_and_aliases_read_standard_encoding() {
    for base in [
        "Helvetica-Bold",
        "Helvetica-BoldOblique",
        "Times-Roman",
        "Times-Italic",
        "Courier-Oblique",
        "Arial",
        "Arial,Bold",
        "ArialMT",
        "TimesNewRoman",
        "TimesNewRoman,BoldItalic",
        "CourierNew",
    ] {
        assert!(bare(base, "\\341 \\252q").contains("Æ “q"), "{base}");
    }
}

#[test]
fn other_fonts_without_an_encoding_refuse_high_bytes_naming_the_font() {
    for (base, escaped) in [
        ("ABCDEF+Garamond", "caf\\351"),
        ("ABCDEF+Garamond", "caf\\303\\251"),
        ("ABCDEF+Helvetica", "caf\\351"),
    ] {
        let content = format!("BT /F1 12 Tf 72 700 Td ({escaped}) Tj ET");
        let message = refusal(&font_pdf(&content, &[&bare_font(base)]));
        assert!(
            message.contains(base) && message.contains("/Encoding"),
            "{base}: {message}"
        );
    }
    assert!(bare("ABCDEF+Garamond", "plain").contains("plain"));
}

#[test]
fn text_outside_any_font_keeps_reading_as_utf8() {
    let before = font_pdf("BT 72 600 Td (caf\\303\\251) Tj ET", &[SYMBOL_FONT]);
    assert!(converts(&before).contains("café"));
    let missing = font_pdf(
        "BT /F9 12 Tf 72 600 Td (caf\\303\\251) Tj ET",
        &[SYMBOL_FONT],
    );
    assert!(converts(&missing).contains("café"));
}
