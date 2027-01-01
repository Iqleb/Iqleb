use super::test_support::*;

const TYPE3: &str = "<< /Type /Font /Subtype /Type3 /FontMatrix [0.001 0 0 0.001 0 0] /FirstChar 32 /LastChar 122 /ToUnicode 6 0 R >>";
const TYPE0: &str = "<< /Type /Font /Subtype /Type0 /BaseFont /AAAAAA+Face /Encoding /Identity-H /DescendantFonts [7 0 R] /ToUnicode 6 0 R >>";
const DESCENDANT: &str = "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /AAAAAA+Face /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /DW 1000 >>";

fn type3_page(codespace: &str, body: &str) -> Vec<u8> {
    font_pdf(
        "BT /F1 12 Tf 72 700 Td (Rev ab) Tj ET",
        &[TYPE3, &cmap(codespace, body)],
    )
}

const ONE_BYTE_ENTRIES: &str = "2 beginbfchar\n<52> <0052>\n<20> <0020>\nendbfchar\n2 beginbfrange\n<65> <65> <0065>\n<61> <62> [<0061> <0062>]\nendbfrange\n1 beginbfchar\n<76> <0076>\nendbfchar";

#[test]
fn a_simple_font_with_a_two_byte_codespace_reads_one_byte_entries() {
    let data = type3_page(TWO_BYTE_CODES, ONE_BYTE_ENTRIES);
    assert!(converts(&data).contains("Rev ab"));
}

#[test]
fn codespace_ranges_of_mixed_or_overlapping_widths_are_not_enforced_for_a_simple_font() {
    for codespace in [
        "2 begincodespacerange\n<00> <7F>\n<0000> <FFFF>\nendcodespacerange",
        "2 begincodespacerange\n<00> <FF>\n<20> <7F>\nendcodespacerange",
        "1 begincodespacerange\n<00> <FFFF>\nendcodespacerange",
        "1 begincodespacerange\n<0000> <FF>\nendcodespacerange",
    ] {
        let data = type3_page(codespace, ONE_BYTE_ENTRIES);
        assert!(converts(&data).contains("Rev ab"), "{codespace}");
    }
}

#[test]
fn a_simple_font_with_a_two_byte_entry_still_refuses() {
    for body in [
        "1 beginbfchar\n<0041> <0042>\nendbfchar",
        "1 beginbfrange\n<0000> <FFFF> <0000>\nendbfrange",
    ] {
        let message = refusal(&type3_page(TWO_BYTE_CODES, body));
        assert!(message.contains("codes longer than one byte"), "{message}");
    }
}

#[test]
fn a_simple_font_with_a_codespace_that_is_not_hexadecimal_still_refuses() {
    let message = refusal(&type3_page(
        "1 begincodespacerange\nzz <FF>\nendcodespacerange",
        ONE_BYTE_ENTRIES,
    ));
    assert!(message.contains("not a hexadecimal string"), "{message}");
    let message = refusal(&type3_page(
        "1 begincodespacerange\n<00> zz\nendcodespacerange",
        ONE_BYTE_ENTRIES,
    ));
    assert!(message.contains("codes longer than one byte"), "{message}");
}

#[test]
fn a_type0_font_whose_map_holds_one_byte_codes_in_a_two_byte_codespace_still_refuses() {
    let map = cmap(TWO_BYTE_CODES, "1 beginbfchar\n<41> <0042>\nendbfchar");
    let data = font_pdf(
        "BT /F1 12 Tf 72 700 Td <0041> Tj ET",
        &[TYPE0, &map, DESCENDANT],
    );
    let message = refusal(&data);
    assert!(
        message.contains("codes that are not two bytes long"),
        "{message}"
    );
}

#[test]
fn a_type0_font_with_a_one_byte_codespace_still_refuses() {
    let map = cmap(ONE_BYTE_CODES, "1 beginbfchar\n<0041> <0042>\nendbfchar");
    let data = font_pdf(
        "BT /F1 12 Tf 72 700 Td <0041> Tj ET",
        &[TYPE0, &map, DESCENDANT],
    );
    let message = refusal(&data);
    assert!(
        message.contains("codes that are not two bytes long"),
        "{message}"
    );
}

#[test]
fn a_type0_codespace_range_with_an_end_of_the_wrong_length_still_refuses() {
    for codespace in ["<0000> <FF>", "<0000> <FFFFFF>"] {
        let map = cmap(
            &format!("1 begincodespacerange\n{codespace}\nendcodespacerange"),
            "1 beginbfchar\n<0041> <0042>\nendbfchar",
        );
        let data = font_pdf(
            "BT /F1 12 Tf 72 700 Td <0041> Tj ET",
            &[TYPE0, &map, DESCENDANT],
        );
        let message = refusal(&data);
        assert!(
            message.contains("codes that are not two bytes long"),
            "{codespace}: {message}"
        );
    }
}
