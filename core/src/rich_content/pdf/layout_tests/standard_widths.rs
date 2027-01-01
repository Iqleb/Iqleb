use super::super::test_support::*;
use super::super::*;
use super::fixtures::*;

const HELVETICA_BOLD_WIN_ANSI: &str =
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>";

fn high_code_pieces(first: &str, first_em: f64, second: &str) -> String {
    pieces(first, 72.0 + first_em * 12.0 / 1000.0 + 0.01, second)
}

#[test]
fn a_piece_ending_in_a_high_code_touches_the_next_piece() {
    for (first, first_em, second, second_font, expected) in [
        (
            "Caesar \\306",
            4501.0,
            "gir",
            HELVETICA_BOLD_WIN_ANSI,
            "\"Caesar Ægir\"",
        ),
        ("3\\274", 1390.0, "in", HELVETICA_BOLD_WIN_ANSI, "\"3¼in\""),
        ("20\\260", 1512.0, "C", HELVETICA_BOLD_WIN_ANSI, "\"20°C\""),
        ("pen\\227", 2668.0, "ink", HELVETICA_WIN_ANSI, "\"pen—ink\""),
    ] {
        let data = font_pdf(
            &high_code_pieces(first, first_em, second),
            &[HELVETICA_WIN_ANSI, second_font],
        );
        assert!(converts(&data).contains(expected), "{expected}");
    }
}

const AFM_SAMPLE_GLYPHS: &str = "Æ¼®©°—”•€…™ƒéÑüçåøßŠžÿÅ";

#[test]
fn standard_widths_match_the_afm_for_sample_glyphs_of_every_family() {
    for (base, expected) in [
        (
            "Helvetica",
            [
                1000, 834, 737, 737, 400, 1000, 333, 350, 556, 1000, 1000, 556, 556, 722, 556, 500,
                556, 611, 611, 667, 500, 500, 667,
            ],
        ),
        (
            "Arial,Bold",
            [
                1000, 834, 737, 737, 400, 1000, 500, 350, 556, 1000, 1000, 556, 556, 722, 611, 556,
                556, 611, 611, 667, 500, 556, 722,
            ],
        ),
        (
            "Times-Roman",
            [
                889, 750, 760, 760, 400, 1000, 444, 350, 500, 1000, 980, 500, 444, 722, 500, 444,
                444, 500, 500, 556, 444, 500, 722,
            ],
        ),
        (
            "TimesNewRoman,Bold",
            [
                1000, 750, 747, 747, 400, 1000, 500, 350, 500, 1000, 1000, 500, 444, 722, 556, 444,
                500, 500, 556, 556, 444, 500, 722,
            ],
        ),
        (
            "Times-Italic",
            [
                889, 750, 760, 760, 400, 889, 556, 350, 500, 889, 980, 500, 444, 667, 500, 444,
                500, 500, 500, 500, 389, 444, 611,
            ],
        ),
        (
            "Times-BoldItalic",
            [
                944, 750, 747, 747, 400, 1000, 500, 350, 500, 1000, 1000, 500, 444, 722, 556, 444,
                500, 500, 500, 556, 389, 444, 667,
            ],
        ),
        ("CourierNew,BoldItalic", [600; 23]),
    ] {
        let widths = standard_widths::standard_widths(base).expect(base);
        let actual: Vec<u16> = AFM_SAMPLE_GLYPHS
            .chars()
            .map(|glyph| widths.width(glyph).expect(base))
            .collect();
        assert_eq!(actual, expected, "{base}");
    }
}

#[test]
fn every_code_of_every_standard_table_follows_the_active_encoding() {
    let text: String = (0x20u8..=0xFF).map(char::from).collect();
    let families = [
        "Helvetica",
        "Helvetica-Bold",
        "Times-Roman",
        "Times-Bold",
        "Times-Italic",
        "Times-BoldItalic",
        "Courier",
    ];
    for (encoding, sums) in [
        (
            LatinEncoding::WinAnsi,
            [120823, 125109, 115160, 119951, 114393, 116587, 134400],
        ),
        (
            LatinEncoding::MacRoman,
            [119245, 123648, 114627, 119362, 113895, 116332, 133600],
        ),
        (
            LatinEncoding::Standard,
            [113901, 117231, 111202, 114389, 110689, 112079, 126900],
        ),
        (
            LatinEncoding::PdfDoc,
            [121753, 126372, 116321, 121174, 115498, 117790, 134100],
        ),
    ] {
        for (family, sum) in families.into_iter().zip(sums) {
            let widths = FontWidths::Standard(
                standard_widths::standard_widths(family).expect(family),
                Some(encoding),
            );
            assert_eq!(
                widths.advance_em(&text),
                f64::from(sum),
                "{family} {}",
                encoding.name()
            );
        }
    }
}

#[test]
fn a_code_without_a_glyph_or_without_an_encoding_keeps_the_half_em_fallback() {
    let table = standard_widths::standard_widths("Helvetica").unwrap();
    let mac = FontWidths::Standard(table, Some(LatinEncoding::MacRoman));
    assert_eq!(mac.advance_em("\u{7F}\u{B0}\u{C5}\u{F0}\u{A1}"), 2400.0);
    let bare = FontWidths::Standard(table, None);
    assert_eq!(bare.advance_em("A\u{C6}"), 667.0 + 500.0);
}

#[test]
fn the_same_byte_is_measured_by_the_encoding_the_font_declares() {
    let mac_roman =
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /MacRomanEncoding >>";
    for (fonts, first) in [
        ([mac_roman, mac_roman], "Caesar \\256"),
        ([HELVETICA, HELVETICA], "Caesar \\341"),
    ] {
        let data = font_pdf(&high_code_pieces(first, 4501.0, "gir"), &fonts);
        assert!(converts(&data).contains("\"Caesar Ægir\""), "{first}");
    }
}
