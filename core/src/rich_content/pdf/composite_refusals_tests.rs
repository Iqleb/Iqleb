use super::test_support::*;

const TYPE0: &str = "<< /Type /Font /Subtype /Type0 /BaseFont /AAAAAA+KozMinPro /Encoding /Identity-H /DescendantFonts [7 0 R] /ToUnicode 6 0 R >>";
const DESCENDANT: &str = "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /AAAAAA+KozMinPro /CIDSystemInfo << /Registry (Adobe) /Ordering (Japan1) /Supplement 6 >> /DW 1000 >>";
const SHOW: &str = "BT /F1 12 Tf 72 700 Td <00030004> Tj ET";

fn two_byte_map() -> String {
    cmap(
        TWO_BYTE_CODES,
        "2 beginbfchar\n<0003> <0048>\n<0004> <0069>\nendbfchar",
    )
}

fn refused(type0: &str, map: &str) -> String {
    refusal(&font_pdf(SHOW, &[type0, map, DESCENDANT]))
}

fn pinned(message: &str, cause: &str) {
    pinned_font(message, "KozMinPro", cause);
}

fn pinned_font(message: &str, font: &str, cause: &str) {
    let expected =
        format!("PDF text in font {font} uses an encoding Iqleb does not decode ({cause})");
    assert!(message.contains(&expected), "{message}");
}

#[test]
fn predefined_cmap_encodings_refuse_naming_the_font_and_the_encoding() {
    for name in [
        "UniJIS-UCS2-H",
        "UniGB-UTF16-H",
        "90ms-RKSJ-H",
        "UniKS-UCS2-H",
    ] {
        let type0 = TYPE0.replace("/Identity-H", &format!("/{name}"));
        pinned(
            &refused(&type0, &two_byte_map()),
            &format!("a Type0 composite font with /Encoding /{name}"),
        );
    }
}

#[test]
fn an_embedded_cmap_encoding_refuses_naming_the_font() {
    let type0 = TYPE0.replace("/Identity-H", "8 0 R");
    let encoding = cmap(
        TWO_BYTE_CODES,
        "1 begincidrange\n<0000> <FFFF> 0\nendcidrange",
    );
    let data = font_pdf(SHOW, &[&type0, &two_byte_map(), DESCENDANT, &encoding]);
    pinned(
        &refusal(&data),
        "a Type0 composite font with an embedded CMap as its /Encoding",
    );
}

#[test]
fn vertical_writing_refuses_naming_the_font_and_the_encoding() {
    for name in ["Identity-V", "UniJIS-UCS2-V", "90ms-RKSJ-V"] {
        let type0 = TYPE0.replace("/Identity-H", &format!("/{name}"));
        pinned(
            &refused(&type0, &two_byte_map()),
            &format!("a Type0 composite font in vertical writing mode (/Encoding /{name})"),
        );
    }
}

#[test]
fn a_composite_font_without_a_to_unicode_map_refuses_naming_the_font() {
    let type0 = TYPE0.replace("/ToUnicode 6 0 R", "");
    pinned(
        &refused(&type0, &two_byte_map()),
        "a Type0 composite font with no /ToUnicode map, whose glyphs Iqleb cannot name",
    );
}

#[test]
fn a_predefined_cmap_without_a_to_unicode_map_refuses_on_the_encoding_first() {
    let type0 = TYPE0
        .replace("/Identity-H", "/UniJIS-UCS2-H")
        .replace("/ToUnicode 6 0 R", "");
    pinned(
        &refused(&type0, &two_byte_map()),
        "a Type0 composite font with /Encoding /UniJIS-UCS2-H",
    );
}

#[test]
fn a_usecmap_in_the_to_unicode_map_refuses_naming_the_font() {
    for chain in ["/Adobe-Japan1-UCS2 usecmap", "/Identity-H usecmap"] {
        let map = cmap(TWO_BYTE_CODES, chain);
        pinned_font(
            &refused(TYPE0, &map),
            "AAAAAA+KozMinPro",
            "a /ToUnicode map with a usecmap reference to another CMap",
        );
    }
}

#[test]
fn mixed_one_and_two_byte_codespace_ranges_refuse_naming_the_font() {
    let map = cmap(
        "2 begincodespacerange\n<00> <80>\n<8140> <FEFE>\nendcodespacerange",
        "1 beginbfchar\n<8140> <3000>\nendbfchar",
    );
    pinned_font(
        &refused(TYPE0, &map),
        "AAAAAA+KozMinPro",
        "a /ToUnicode map with codes that are not two bytes long",
    );
    let reversed = cmap(
        "2 begincodespacerange\n<8140> <FEFE>\n<00> <80>\nendcodespacerange",
        "1 beginbfchar\n<8140> <3000>\nendbfchar",
    );
    pinned_font(
        &refused(TYPE0, &reversed),
        "AAAAAA+KozMinPro",
        "a /ToUnicode map with codes that are not two bytes long",
    );
}
