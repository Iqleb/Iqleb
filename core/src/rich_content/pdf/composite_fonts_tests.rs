use super::test_support::{stream_object as stream, *};
use super::*;

const TYPE0: &str = "<< /Type /Font /Subtype /Type0 /BaseFont /AAAAAA+LiberationSerif /Encoding /Identity-H /DescendantFonts [7 0 R] /ToUnicode 6 0 R >>";
const DESCENDANT: &str = "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /AAAAAA+LiberationSerif /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /DW 1000 /W [3 [500 722] 5 6 333] >>";

fn two_byte_map() -> String {
    cmap(TWO_BYTE_CODES, "3 beginbfchar\n<0003> <0048>\n<0004> <0069>\n<0005> <0020>\nendbfchar\n1 beginbfrange\n<0010> <0012> <0061>\nendbfrange")
}

fn page(content: &str, type0: &str, map: &str, descendant: &str) -> Vec<u8> {
    font_pdf(content, &[type0, map, descendant])
}

#[test]
fn identity_h_hex_codes_read_through_the_two_byte_map() {
    let data = page(
        "BT /F1 12 Tf 72 700 Td <0003000400050010 0011 0012> Tj ET",
        TYPE0,
        &two_byte_map(),
        DESCENDANT,
    );
    let text = converts(&data);
    assert!(text.contains("Hi abc"), "{text}");
}

#[test]
fn a_two_byte_literal_string_reads_like_the_hex_string() {
    let data = page(
        "BT /F1 12 Tf 72 700 Td (\\000\\003\\000\\004) Tj ET",
        TYPE0,
        &two_byte_map(),
        DESCENDANT,
    );
    assert!(converts(&data).contains("Hi"));
}

fn refused(type0: &str, map: &str, descendant: &str, content: &str) -> String {
    refusal(&page(content, type0, map, descendant))
}

const SHOW: &str = "BT /F1 12 Tf 72 700 Td <00030004> Tj ET";

#[test]
fn a_surrogate_pair_destination_reads_as_one_character() {
    let map = cmap(
        TWO_BYTE_CODES,
        "1 beginbfchar\n<0003> <D835DC00>\nendbfchar",
    );
    let text = converts(&page(
        "BT /F1 12 Tf 72 700 Td <0003> Tj ET",
        TYPE0,
        &map,
        DESCENDANT,
    ));
    assert!(text.contains('\u{1D400}'), "{text}");
}

#[test]
fn a_lone_surrogate_destination_refuses() {
    let map = cmap(TWO_BYTE_CODES, "1 beginbfchar\n<0003> <D835>\nendbfchar");
    let message = refused(TYPE0, &map, DESCENDANT, SHOW);
    assert!(message.contains("not UTF-16 text"), "{message}");
}

#[test]
fn a_range_over_half_of_the_two_byte_codes_converts_in_one_entry() {
    let map = cmap(
        TWO_BYTE_CODES,
        "1 beginbfrange\n<0000> <7FFF> <0100>\nendbfrange",
    );
    let text = converts(&page(
        "BT /F1 12 Tf 72 700 Td <00007FFF> Tj ET",
        TYPE0,
        &map,
        DESCENDANT,
    ));
    assert!(text.contains("\u{100}\u{80ff}"), "{text}");
}

#[test]
fn a_range_whose_destination_runs_past_the_basic_plane_refuses() {
    let map = cmap(
        TWO_BYTE_CODES,
        "1 beginbfrange\n<0000> <00FF> <FFF0>\nendbfrange",
    );
    let message = refused(TYPE0, &map, DESCENDANT, SHOW);
    assert!(message.contains("runs past U+FFFF"), "{message}");
}

#[test]
fn a_code_the_two_byte_map_does_not_define_refuses_with_the_code() {
    let message = refused(
        TYPE0,
        &two_byte_map(),
        DESCENDANT,
        "BT /F1 12 Tf 72 700 Td <0099 0003> Tj ET",
    );
    assert!(
        message.contains("0x0099") && message.contains("/ToUnicode"),
        "{message}"
    );
}

#[test]
fn a_string_that_ends_in_half_a_code_refuses() {
    let message = refused(
        TYPE0,
        &two_byte_map(),
        DESCENDANT,
        "BT /F1 12 Tf 72 700 Td <000300> Tj ET",
    );
    assert!(message.contains("half of a two-byte code"), "{message}");
}

#[test]
fn full_range_entries_past_the_assignment_limit_stop_early() {
    let ranges = |count: usize| {
        let mut body = format!("{count} beginbfrange\n");
        for _ in 0..count {
            body.push_str("<0000> <D7FF> <0000>\n");
        }
        body.push_str("endbfrange");
        page(SHOW, TYPE0, &cmap(TWO_BYTE_CODES, &body), DESCENDANT)
    };
    assert!(document_text(&ranges(18), &ProcessingLimits::default()).is_ok());
    let error = parse_pdf(
        &ranges(19),
        &ProcessingLimits::default(),
        &WorkControl::default(),
    )
    .expect_err("19 full ranges are 1,050,624 assignments");
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
}

#[test]
fn a_huge_destination_array_and_nested_arrays_stay_bounded() {
    let mut body = String::from("1 beginbfrange\n<0000> <FFFF> [");
    for _ in 0..70_000 {
        body.push_str("<0041>");
    }
    body.push_str("]\nendbfrange");
    let text = converts(&page(SHOW, TYPE0, &cmap(TWO_BYTE_CODES, &body), DESCENDANT));
    assert!(text.contains("AA"), "{text}");
    let nested = cmap(
        TWO_BYTE_CODES,
        "1 beginbfrange\n<0000> <0001> [[<0041>]]\nendbfrange",
    );
    let message = refused(TYPE0, &nested, DESCENDANT, SHOW);
    assert!(message.contains("not UTF-16 text"), "{message}");
}

#[test]
fn a_destination_of_seventeen_units_refuses_and_sixteen_amplify_no_further() {
    let sixteen = "0041".repeat(16);
    let map = cmap(
        TWO_BYTE_CODES,
        &format!("1 beginbfchar\n<0003> <{sixteen}>\nendbfchar"),
    );
    let text = converts(&page(
        "BT /F1 12 Tf 72 700 Td <0003> Tj ET",
        TYPE0,
        &map,
        DESCENDANT,
    ));
    assert!(text.contains(&"A".repeat(16)));
    let seventeen = cmap(
        TWO_BYTE_CODES,
        &format!("1 beginbfchar\n<0003> <{sixteen}0041>\nendbfchar"),
    );
    assert!(refused(TYPE0, &seventeen, DESCENDANT, SHOW).contains("not UTF-16 text"));
}

#[test]
fn expansion_beyond_the_input_counts_toward_the_text_budget() {
    let sixteen = "0041".repeat(16);
    let map = cmap(
        TWO_BYTE_CODES,
        &format!("1 beginbfchar\n<0003> <{sixteen}>\nendbfchar"),
    );
    let codes = "0003".repeat(1_000);
    let data = page(
        &format!("BT /F1 12 Tf 72 700 Td <{codes}> Tj ET"),
        TYPE0,
        &map,
        DESCENDANT,
    );
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_text_bytes = 10_000;
    let error =
        parse_pdf(&data, &limits, &WorkControl::default()).expect_err("16000 bytes of text");
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
}

#[test]
fn the_table_is_charged_to_the_retained_budget_and_released_after_the_page() {
    let data = page(SHOW, TYPE0, &two_byte_map(), DESCENDANT);
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_retained_bytes = 1_000_000;
    let error = parse_pdf(&data, &limits, &WorkControl::default()).expect_err("a 6 MiB table");
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    assert_eq!(error.resource(), Some("retained parser bytes"));

    let two_pages = two_page_pdf();
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_retained_bytes = 8_000_000;
    let text = document_text(&two_pages, &limits).expect("one table at a time");
    assert!(text.matches("Hi").count() >= 2, "{text}");
}

fn two_page_pdf() -> Vec<u8> {
    let content = "BT /F1 12 Tf 72 700 Td <00030004> Tj ET";
    let page = |contents: u32| {
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 7 0 R >> >> /Contents {contents} 0 R >>")
    };
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_owned(),
        page(5),
        page(6),
        stream(content),
        stream(content),
        TYPE0
            .replace("6 0 R", "8 0 R")
            .replace("[7 0 R]", "[9 0 R]"),
        two_byte_map(),
        DESCENDANT.to_owned(),
    ];
    let mut data = b"%PDF-1.4\n".to_vec();
    for (index, object) in objects.drain(..).enumerate() {
        data.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", index + 1).as_bytes());
    }
    data.extend_from_slice(b"trailer\n<< /Size 10 /Root 1 0 R >>\n%%EOF\n");
    data
}

#[test]
fn only_identity_h_with_a_map_and_a_cid_descendant_converts() {
    for (type0, cause) in [
        (TYPE0.replace("/Identity-H", "9 0 R"), "embedded CMap"),
        (
            TYPE0.replace("/Encoding /Identity-H", ""),
            "with no /Encoding",
        ),
        (
            TYPE0.replace("[7 0 R]", "[]"),
            "not a CIDFontType0 or CIDFontType2",
        ),
        (
            TYPE0.replace("[7 0 R]", "[7 0 R 7 0 R]"),
            "not a CIDFontType0 or CIDFontType2",
        ),
        (
            TYPE0.replace("/DescendantFonts [7 0 R]", ""),
            "not a CIDFontType0 or CIDFontType2",
        ),
    ] {
        let message = refused(&type0, &two_byte_map(), DESCENDANT, SHOW);
        assert!(
            message.contains("Type0 composite font") && message.contains(cause),
            "{cause}: {message}"
        );
    }
    let type3 = DESCENDANT.replace("CIDFontType2", "Type3");
    assert!(refused(TYPE0, &two_byte_map(), &type3, SHOW).contains("not a CIDFontType0"));
}

#[test]
fn a_cid_font_type0_descendant_and_an_inline_descendant_dictionary_convert() {
    let descendant = DESCENDANT.replace("CIDFontType2", "CIDFontType0");
    let text = converts(&page(SHOW, TYPE0, &two_byte_map(), &descendant));
    assert!(text.contains("Hi"), "{text}");
    let inline = TYPE0.replace(
        "[7 0 R]",
        "[<< /Type /Font /Subtype /CIDFontType2 /BaseFont /X /DW 500 >>]",
    );
    assert!(converts(&page(SHOW, &inline, &two_byte_map(), "null")).contains("Hi"));
    let indirect_array = TYPE0.replace("[7 0 R]", "8 0 R");
    let data = font_pdf(
        SHOW,
        &[&indirect_array, &two_byte_map(), DESCENDANT, "[7 0 R]"],
    );
    assert!(converts(&data).contains("Hi"));
}

#[test]
fn widths_from_w_and_dw_decide_whether_pieces_join() {
    let joined = |gap: f64| {
        let content = format!(
            "BT /F1 12 Tf 72 700 Td <0003> Tj {gap} 0 Td <0004> Tj ET",
            gap = 6.0 + gap
        );
        converts(&page(&content, TYPE0, &two_byte_map(), DESCENDANT))
    };
    assert!(joined(0.0).contains("Hi"), "{}", joined(0.0));
    assert!(joined(4.0).contains("H i"), "{}", joined(4.0));
    let wide = DESCENDANT.replace("[3 [500 722] 5 6 333]", "[]");
    let content = "BT /F1 12 Tf 72 700 Td <0003> Tj 6 0 Td <0004> Tj ET";
    let text = converts(&page(content, TYPE0, &two_byte_map(), &wide));
    assert!(
        text.contains("H i") || text.contains("H") && !text.contains("Hi"),
        "{text}"
    );
}

#[test]
fn character_spacing_counts_codes_and_word_spacing_ignores_two_byte_codes() {
    let content = "BT /F1 12 Tf 72 700 Td 10 Tw <000300050004> Tj ET";
    let text = converts(&page(content, TYPE0, &two_byte_map(), DESCENDANT));
    assert!(text.contains("H i"), "{text}");
}

#[test]
fn a_malformed_or_hostile_w_array_does_not_change_the_text() {
    for widths in [
        "[3 [500 /x 7] ]",
        "[9999999 [1]]",
        "[3 2 500]",
        "[-1 5 5]",
        "[3 ]",
        "7 0 R",
    ] {
        let descendant = DESCENDANT.replace("[3 [500 722] 5 6 333]", widths);
        let text = document_text(
            &page(SHOW, TYPE0, &two_byte_map(), &descendant),
            &ProcessingLimits::default(),
        )
        .unwrap_or_else(|error| panic!("{widths}: {error:?}"));
        assert!(text.contains("Hi"), "{widths}: {text}");
    }
    let mut huge = String::from("[0 [");
    for _ in 0..100_000 {
        huge.push_str("500 ");
    }
    huge.push_str("]]");
    let descendant = DESCENDANT.replace("[3 [500 722] 5 6 333]", &huge);
    assert!(converts(&page(SHOW, TYPE0, &two_byte_map(), &descendant)).contains("Hi"));
}

#[test]
fn invisible_composite_text_is_never_decoded() {
    let content =
        "BT /F1 12 Tf 3 Tr 72 700 Td <0099> Tj ET BT 0 Tr /F1 12 Tf 72 680 Td <0003> Tj ET";
    assert!(converts(&page(content, TYPE0, &two_byte_map(), DESCENDANT)).contains('H'));
}

#[test]
fn widths_listed_after_the_first_thousand_entries_still_apply() {
    let mut widths = String::from("[");
    for code in 100..1_400 {
        widths.push_str(&format!("{code} {code} 100 "));
    }
    widths.push_str("3 3 500]");
    let descendant = DESCENDANT.replace("[3 [500 722] 5 6 333]", &widths);
    let content = "BT /F1 12 Tf 72 700 Td <0003> Tj 6 0 Td <0004> Tj ET";
    let text = converts(&page(content, TYPE0, &two_byte_map(), &descendant));
    assert!(text.contains("Hi"), "{text}");
}

fn width_cap_map() -> String {
    cmap(TWO_BYTE_CODES, "5 beginbfchar\n<0000> <0058>\n<0003> <0048>\n<0004> <0069>\n<0005> <0021>\n<4000> <0069>\nendbfchar")
}

fn joined(widths: &str, content: &str, needle: &str) -> bool {
    let descendant = DESCENDANT.replace("[3 [500 722] 5 6 333]", widths);
    document_text(
        &page(content, TYPE0, &width_cap_map(), &descendant),
        &ProcessingLimits::default(),
    )
    .is_ok_and(|text| text.contains(needle))
}

#[test]
fn a_width_for_code_zero_applies() {
    let content = "BT /F1 12 Tf 72 700 Td <0000> Tj 6 0 Td <0004> Tj ET";
    assert!(joined("[0 0 500]", content, "Xi"));
    assert!(joined("[0 [500]]", content, "Xi"));
    assert!(!joined("[1 1 500]", content, "Xi"));
}

#[test]
fn the_width_list_stops_at_sixteen_thousand_three_hundred_eighty_four_spans() {
    let content = "BT /F1 12 Tf 72 700 Td <0003> Tj 1.2 0 Td <4000> Tj 6 0 Td <0005> Tj ET";
    let ranges = |count: usize| {
        let mut widths = String::from("[");
        for code in 0..count {
            let code = code + 100;
            widths.push_str(&format!("{code} {code} 100 "));
        }
        widths.push_str("3 3 100 16384 16384 500]");
        widths
    };
    assert!(joined(&ranges(16_382), content, "Hi!"));
    assert!(!joined(&ranges(16_383), content, "Hi!"));
    let list = |start: usize, count: usize| {
        let mut widths = format!("[{start} [");
        for _ in 0..count {
            widths.push_str("100 ");
        }
        widths.push_str("500]]");
        widths
    };
    assert!(joined(&list(1, 16_383), content, "Hi!"));
    assert!(!joined(&list(0, 16_384), content, "Hi!"));
}

fn form_pdf(paints: usize) -> Vec<u8> {
    let page_content = "/Fm1 Do ".repeat(paints);
    let form_content = "BT /F1 12 Tf 72 700 Td <00030004> Tj ET";
    let padded_map = cmap(
        TWO_BYTE_CODES,
        &format!(
            "{}\n1 beginbfchar\n<0003> <0048>\n<0004> <0069>\nendbfchar",
            "%".repeat(2_000)
        ),
    );
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /XObject << /Fm1 5 0 R >> >> /Contents 4 0 R >>".to_owned(),
        stream(&page_content),
        format!(
            "<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] /Resources << /Font << /F1 6 0 R >> >> /Length {} >>\nstream\n{form_content}\nendstream",
            form_content.len()
        ),
        TYPE0.replace("7 0 R", "8 0 R").replace("6 0 R", "7 0 R"),
        padded_map,
        DESCENDANT.to_owned(),
    ];
    let mut data = b"%PDF-1.4\n".to_vec();
    for (index, object) in objects.iter().enumerate() {
        data.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", index + 1).as_bytes());
    }
    data.extend_from_slice(b"trailer\n<< /Size 9 /Root 1 0 R >>\n%%EOF\n");
    data
}

fn stream_bytes_needed(data: &[u8]) -> u64 {
    smallest_passing(|limit| {
        let mut limits = ProcessingLimits::default();
        limits.pdf.max_all_stream_bytes = limit;
        document_text(data, &limits).is_ok()
    })
}

#[test]
fn a_composite_font_painted_in_a_form_many_times_reads_its_map_once() {
    assert!(converts(&form_pdf(3)).contains("Hi"));
    let one = stream_bytes_needed(&form_pdf(1));
    let many = stream_bytes_needed(&form_pdf(40));
    assert!(many - one < 40 * 100, "{one} {many}");
}

fn gap_text(descendant: &str, gap: f64) -> Option<String> {
    let content = format!("BT /F1 12 Tf 72 700 Td <0003> Tj {gap} 0 Td <0004> Tj ET");
    document_text(
        &page(&content, TYPE0, &two_byte_map(), descendant),
        &ProcessingLimits::default(),
    )
    .ok()
}

#[test]
fn a_glyph_without_a_w_entry_advances_by_dw_and_one_thousand_without_dw() {
    let narrow = DESCENDANT.replace("/DW 1000 /W [3 [500 722] 5 6 333]", "/DW 500");
    assert!(gap_text(&narrow, 6.0).is_some_and(|text| text.contains("Hi")));
    assert!(gap_text(&narrow, 12.0).is_some_and(|text| text.contains("H i")));
    let default = DESCENDANT.replace("/DW 1000 /W [3 [500 722] 5 6 333]", "");
    assert!(gap_text(&default, 12.0).is_some_and(|text| text.contains("Hi")));
    assert!(gap_text(&default, 18.0).is_some_and(|text| text.contains("H i")));
}

#[test]
fn two_fonts_with_dictionaries_of_one_length_keep_their_own_widths() {
    let first = TYPE0
        .replace("[7 0 R]", "[8 0 R]")
        .replace("6 0 R", "7 0 R");
    let second = TYPE0
        .replace("[7 0 R]", "[9 0 R]")
        .replace("6 0 R", "7 0 R");
    let narrow = DESCENDANT.replace("[3 [500 722] 5 6 333]", "[3 [500]]");
    let wide = DESCENDANT.replace("[3 [500 722] 5 6 333]", "[3 [1000]]");
    assert_eq!(first.len(), second.len());
    let content = "BT /F1 12 Tf 72 700 Td <0003> Tj 6 0 Td <0004> Tj ET BT /F2 12 Tf 72 680 Td <0003> Tj 12 0 Td <0004> Tj ET";
    let data = font_pdf(content, &[&first, &second, &two_byte_map(), &narrow, &wide]);
    let text = converts(&data);
    assert!(text.contains("Hi") && !text.contains("H i"), "{text}");
}

#[test]
fn one_map_stream_read_by_a_simple_font_and_a_composite_font_is_read_once_per_width() {
    let simple = "<< /Type /Font /Subtype /TrueType /BaseFont /BAAAAA+Plain /ToUnicode 7 0 R >>";
    let composite = TYPE0
        .replace("[7 0 R]", "[8 0 R]")
        .replace("6 0 R", "7 0 R");
    let one_byte = stream(
        "begincmap\n1 begincodespacerange\n<00> <FF>\nendcodespacerange\n1 beginbfchar\n<03> <0048>\nendbfchar\nendcmap",
    );
    let data = font_pdf(
        "BT /F1 12 Tf 72 700 Td <03> Tj ET BT /F2 12 Tf 72 680 Td <0003> Tj ET",
        &[simple, &composite, &one_byte, DESCENDANT],
    );
    let message = refusal(&data);
    assert!(message.contains("not two bytes long"), "{message}");
}

#[test]
fn whitespace_inside_cmap_hex_strings_is_ignored_and_an_odd_digit_pads_with_zero() {
    let spaced = cmap(
        TWO_BYTE_CODES,
        "1 beginbfchar\n<00 0\n3> <00\t48>\nendbfchar",
    );
    let text = converts(&page(
        "BT /F1 12 Tf 72 700 Td <0003> Tj ET",
        TYPE0,
        &spaced,
        DESCENDANT,
    ));
    assert!(text.contains('H'), "{text}");
    let odd = cmap(TWO_BYTE_CODES, "1 beginbfchar\n<300> <0048>\nendbfchar");
    let data = page(
        "BT /F1 12 Tf 72 700 Td <3000> Tj ET",
        TYPE0,
        &odd,
        DESCENDANT,
    );
    assert!(converts(&data).contains('H'));
}

#[test]
fn character_spacing_is_added_once_per_two_byte_code() {
    let spaced = |gap: f64| {
        let content = format!("BT /F1 12 Tf 3 Tc 72 700 Td <0003> Tj {gap} 0 Td <0004> Tj ET");
        converts(&page(&content, TYPE0, &two_byte_map(), DESCENDANT))
    };
    assert!(spaced(9.0).contains("Hi"));
    assert!(spaced(12.0).contains("H i"));
}

#[test]
fn a_two_byte_table_is_charged_ninety_six_bytes_per_slot() {
    let table = 65_536 * 96;
    let composite = retained_needed(&page(SHOW, TYPE0, &two_byte_map(), DESCENDANT));
    let plain = retained_needed(&font_pdf(
        "BT /F1 12 Tf 72 700 Td (A) Tj ET",
        &[HELVETICA_WIN_ANSI],
    ));
    assert!(composite >= table, "{composite}");
    assert!(composite - plain < table + 20_000, "{composite} {plain}");
}

#[test]
fn the_last_two_byte_code_is_in_the_table() {
    let map = cmap(
        TWO_BYTE_CODES,
        "1 beginbfchar\n<FFFF> <0048>\n<8000> <0069>\nendbfchar",
    );
    let data = page(
        "BT /F1 12 Tf 72 700 Td <FFFF8000> Tj ET",
        TYPE0,
        &map,
        DESCENDANT,
    );
    assert!(converts(&data).contains("Hi"));
}

#[test]
fn a_sixteen_digit_code_reads_as_too_long_and_a_seventeenth_digit_is_not_hexadecimal() {
    let sixteen = cmap(
        TWO_BYTE_CODES,
        "1 beginbfchar\n<0000000000000003> <0048>\nendbfchar",
    );
    let message = refused(TYPE0, &sixteen, DESCENDANT, SHOW);
    assert!(message.contains("not two bytes long"), "{message}");
    let seventeen = cmap(
        TWO_BYTE_CODES,
        "1 beginbfchar\n<00000000000000003> <0048>\nendbfchar",
    );
    let message = refused(TYPE0, &seventeen, DESCENDANT, SHOW);
    assert!(message.contains("not a hexadecimal string"), "{message}");
}

#[test]
fn a_one_byte_table_is_charged_for_its_256_slots_only() {
    let simple = "<< /Type /Font /Subtype /TrueType /BaseFont /BAAAAA+Plain /ToUnicode 6 0 R >>";
    let one_byte = stream(
        "begincmap\n1 begincodespacerange\n<00> <FF>\nendcodespacerange\n1 beginbfchar\n<03> <0048>\nendbfchar\nendcmap",
    );
    let data = font_pdf("BT /F1 12 Tf 72 700 Td <03> Tj ET", &[simple, &one_byte]);
    let plain = retained_needed(&font_pdf(
        "BT /F1 12 Tf 72 700 Td (A) Tj ET",
        &[HELVETICA_WIN_ANSI],
    ));
    let needed = retained_needed(&data);
    assert!(needed >= 256 * 96, "{needed}");
    assert!(needed - plain < 256 * 96 + 20_000, "{needed} {plain}");
}

#[test]
fn a_long_encoding_name_is_cut_to_sixty_four_characters_in_the_refusal() {
    let name = format!("/{}", "A".repeat(70));
    let type0 = TYPE0.replace("/Identity-H", &name);
    let message = refused(&type0, &two_byte_map(), DESCENDANT, SHOW);
    assert!(
        message.contains(&format!("/{}", "A".repeat(63))),
        "{message}"
    );
    assert!(!message.contains(&"A".repeat(64)), "{message}");
}

#[test]
fn spaces_inside_the_descendant_array_are_skipped() {
    let spaced = TYPE0.replace(
        "[7 0 R]",
        "[ << /Type /Font /Subtype /CIDFontType2 /BaseFont /X /DW 500 >> ]",
    );
    assert!(converts(&page(SHOW, &spaced, &two_byte_map(), "null")).contains("Hi"));
}

#[test]
fn a_w_range_gives_every_code_from_its_first_to_its_last_that_width() {
    let map = cmap(TWO_BYTE_CODES,
        "5 beginbfchar\n<0003> <0048>\n<0004> <0069>\n<0005> <0078>\n<0006> <0079>\n<0007> <0061>\nendbfchar",
    );
    let descendant = DESCENDANT.replace("[3 [500 722] 5 6 333]", "[3 5 500]");
    let line = |code: &str, gap: f64, y: u32| {
        format!("BT /F1 12 Tf 72 {y} Td <{code}> Tj {gap} 0 Td <0007> Tj ET ")
    };
    let content = [
        line("0003", 6.0, 700),
        line("0004", 6.0, 680),
        line("0005", 6.0, 660),
        line("0006", 12.0, 640),
    ]
    .concat();
    let text = converts(&page(&content, TYPE0, &map, &descendant));
    for joined in ["Ha", "ia", "xa", "ya"] {
        assert!(text.contains(joined), "{joined}: {text}");
    }
    for split in ["H a", "i a", "x a", "y a"] {
        assert!(!text.contains(split), "{split}: {text}");
    }
}

fn reads(document: &str, expected: &str) -> bool {
    document.contains(format!("{expected:?}").trim_matches('"'))
}

fn show(codes: &str) -> String {
    format!("BT /F1 12 Tf 72 700 Td <{codes}> Tj ET")
}

#[test]
fn an_empty_bfchar_destination_adds_no_text() {
    let map = cmap(
        TWO_BYTE_CODES,
        "2 beginbfchar\n<0003> <0048>\n<0004> <>\nendbfchar",
    );
    let text = converts(&page(&show("000300040003"), TYPE0, &map, DESCENDANT));
    assert!(text.contains("HH"), "{text}");
}

#[test]
fn an_empty_destination_in_a_bfrange_array_adds_no_text() {
    let map = cmap(
        TWO_BYTE_CODES,
        "1 beginbfrange\n<0003> <0005> [<0048> <> <0049>]\nendbfrange",
    );
    let text = converts(&page(&show("000300040005"), TYPE0, &map, DESCENDANT));
    assert!(text.contains("HI"), "{text}");
}

#[test]
fn a_map_whose_only_entry_is_empty_reads_as_empty_text() {
    let map = cmap(TWO_BYTE_CODES, "1 beginbfchar\n<0003> <>\nendbfchar");
    let data = page(&show("0003"), TYPE0, &map, DESCENDANT);
    assert!(document_text(&data, &ProcessingLimits::default()).is_ok());
}

#[test]
fn an_empty_start_of_a_bfrange_still_refuses() {
    let map = cmap(
        TWO_BYTE_CODES,
        "1 beginbfrange\n<0003> <0004> <>\nendbfrange",
    );
    let message = refused(TYPE0, &map, DESCENDANT, SHOW);
    assert!(message.contains("not UTF-16 text"), "{message}");
}

#[test]
fn odd_length_and_lone_surrogate_destinations_still_refuse_beside_an_empty_one() {
    for destination in ["<0048 00>", "<DC00>", "<D800 0041>"] {
        let map = cmap(
            TWO_BYTE_CODES,
            &format!("2 beginbfchar\n<0003> <>\n<0004> {destination}\nendbfchar"),
        );
        let message = refused(TYPE0, &map, DESCENDANT, SHOW);
        assert!(
            message.contains("not UTF-16 text"),
            "{destination}: {message}"
        );
    }
}

#[test]
fn a_five_hex_digit_destination_refuses() {
    let map = cmap(TWO_BYTE_CODES, "1 beginbfchar\n<0003> <1F600>\nendbfchar");
    let message = refused(TYPE0, &map, DESCENDANT, SHOW);
    assert!(message.contains("not UTF-16 text"), "{message}");
}

#[test]
fn codes_without_an_entry_after_a_mapped_code_add_no_text() {
    let map = cmap(
        TWO_BYTE_CODES,
        "2 beginbfchar\n<0003> <05B405C1>\n<0005> <05E9>\nendbfchar",
    );
    let text = converts(&page(&show("000300040005"), TYPE0, &map, DESCENDANT));
    assert!(reads(&text, "\u{5e9}\u{5c1}\u{5b4}"), "{text}");
    let trailing = converts(&page(&show("00030004"), TYPE0, &map, DESCENDANT));
    assert!(reads(&trailing, "\u{5b4}\u{5c1}"), "{trailing}");
}

#[test]
fn a_string_that_starts_with_or_holds_only_codes_without_an_entry_refuses() {
    let map = cmap(TWO_BYTE_CODES, "1 beginbfchar\n<0003> <0048>\nendbfchar");
    for codes in ["0004", "00040003", "000400040003"] {
        let message = refused(TYPE0, &map, DESCENDANT, &show(codes));
        assert!(message.contains("0x0004"), "{codes}: {message}");
    }
}

#[test]
fn more_codes_without_an_entry_than_codes_with_one_refuse() {
    let map = cmap(TWO_BYTE_CODES, "1 beginbfchar\n<0003> <0048>\nendbfchar");
    let message = refused(TYPE0, &map, DESCENDANT, &show("000300040005"));
    assert!(message.contains("0x0005"), "{message}");
    let equal = converts(&page(&show("00030004"), TYPE0, &map, DESCENDANT));
    assert!(equal.contains('H'), "{equal}");
}

#[test]
fn a_code_without_an_entry_in_a_one_byte_font_still_refuses_after_a_mapped_code() {
    let font = "<< /Type /Font /Subtype /Type1 /BaseFont /KNEUFH+CMR10 /ToUnicode 6 0 R >>";
    let map = stream("/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n1 begincodespacerange\n<00> <FF>\nendcodespacerange\n1 beginbfchar\n<01> <0048>\nendbfchar\nendcmap\nend\nend");
    let data = font_pdf("BT /F1 12 Tf 72 700 Td (\\001\\002) Tj ET", &[font, &map]);
    assert!(refusal(&data).contains("code 0x02"));
}

#[test]
fn multi_codepoint_and_surrogate_pair_destinations_precede_trailing_codes() {
    let map = cmap(
        TWO_BYTE_CODES,
        "2 beginbfchar\n<0003> <0915094D0937>\n<0005> <D835DC00>\nendbfchar",
    );
    let text = converts(&page(&show("0003000400050006"), TYPE0, &map, DESCENDANT));
    assert!(reads(&text, "\u{915}\u{94d}\u{937}\u{1D400}"), "{text}");
}

#[test]
fn an_entry_beyond_the_codespace_is_still_read() {
    let map = stream("/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n1 begincodespacerange\n<0000> <00FF>\nendcodespacerange\n1 beginbfchar\n<0300> <0048>\nendbfchar\nendcmap\nend\nend");
    let text = converts(&page(&show("0300"), TYPE0, &map, DESCENDANT));
    assert!(text.contains('H'), "{text}");
}

#[test]
fn a_code_without_an_entry_in_its_own_string_after_a_mapped_string_adds_no_text() {
    let map = cmap(
        TWO_BYTE_CODES,
        "2 beginbfchar\n<0003> <05B405C1>\n<0005> <05E9>\nendbfchar",
    );
    let content = "BT /F1 12 Tf 72 700 Td <0003> Tj 1 0 0 1 80 700 Tm <0004> Tj 1 0 0 1 90 700 Tm <0005> Tj ET";
    let text = converts(&page(content, TYPE0, &map, DESCENDANT));
    assert!(reads(&text, "\u{5e9} \u{5c1}\u{5b4}"), "{text}");
}

fn two_font_pdf(content: &str, first_map: &str, second_map: &str, second_in_form: bool) -> Vec<u8> {
    let second_font = TYPE0.replace("7 0 R", "10 0 R").replace("6 0 R", "9 0 R");
    let form_content = "BT /F2 12 Tf 72 680 Td <FORM> Tj ET";
    let (page_content, form_codes) = match content.split_once('|') {
        Some((page_codes, form_codes)) if second_in_form => (page_codes.to_owned(), form_codes),
        _ => (content.to_owned(), ""),
    };
    let form = form_content.replace("<FORM>", &format!("<{form_codes}>"));
    let resources = if second_in_form {
        "<< /Font << /F1 5 0 R >> /XObject << /Fm1 11 0 R >> >>"
    } else {
        "<< /Font << /F1 5 0 R /F2 8 0 R >> >>"
    };
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources {resources} /Contents 4 0 R >>"),
        stream(&page_content),
        TYPE0.to_owned(),
        first_map.to_owned(),
        DESCENDANT.to_owned(),
        second_font,
        second_map.to_owned(),
        DESCENDANT.to_owned(),
    ];
    if second_in_form {
        objects.push(format!(
            "<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] /Resources << /Font << /F2 8 0 R >> >> /Length {} >>\nstream\n{form}\nendstream",
            form.len()
        ));
    }
    let mut data = b"%PDF-1.4\n".to_vec();
    for (index, object) in objects.iter().enumerate() {
        data.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", index + 1).as_bytes());
    }
    data.extend_from_slice(b"trailer\n<< /Size 12 /Root 1 0 R >>\n%%EOF\n");
    data
}

fn one_entry_map() -> String {
    cmap(TWO_BYTE_CODES, "1 beginbfchar\n<0003> <0048>\nendbfchar")
}

fn first_font_then_second(first_codes: &str, second_codes: &str, in_form: bool) -> Vec<u8> {
    let first = format!("BT /F1 12 Tf 72 700 Td <{first_codes}> Tj ET");
    let content = if in_form {
        format!("{first} /Fm1 Do|{second_codes}")
    } else {
        format!("{first} BT /F2 12 Tf 72 680 Td <{second_codes}> Tj ET")
    };
    two_font_pdf(&content, &one_entry_map(), &one_entry_map(), in_form)
}

#[test]
fn a_second_font_whose_first_code_has_no_entry_refuses_after_a_font_with_many_mapped_codes() {
    let many = "0003".repeat(10);
    for in_form in [false, true] {
        let message = refusal(&first_font_then_second(&many, "0004", in_form));
        assert!(message.contains("0x0004"), "form {in_form}: {message}");
    }
}

#[test]
fn each_font_counts_its_own_codes_without_an_entry() {
    let many = "0003".repeat(10);
    for in_form in [false, true] {
        let message = refusal(&first_font_then_second(&many, "0003000400040004", in_form));
        assert!(message.contains("0x0004"), "form {in_form}: {message}");
        let own = converts(&first_font_then_second(&many, "000300040003", in_form));
        assert!(own.contains("HH"), "form {in_form}: {own}");
    }
}

#[test]
fn an_invalid_element_in_a_bfrange_destination_array_refuses() {
    for element in ["<D800>", "<DC00>", "<004100>", "<0048 00>"] {
        let map = cmap(
            TWO_BYTE_CODES,
            &format!("1 beginbfrange\n<0003> <0004> [{element} <0041>]\nendbfrange"),
        );
        let message = refused(TYPE0, &map, DESCENDANT, SHOW);
        assert!(message.contains("not UTF-16 text"), "{element}: {message}");
    }
}

#[test]
fn an_empty_entry_counts_as_an_entry_for_the_codes_after_it() {
    let only = cmap(TWO_BYTE_CODES, "1 beginbfchar\n<0003> <>\nendbfchar");
    let data = page(&show("00030004"), TYPE0, &only, DESCENDANT);
    assert!(document_text(&data, &ProcessingLimits::default()).is_ok());
    let map = cmap(
        TWO_BYTE_CODES,
        "2 beginbfchar\n<0003> <>\n<0005> <0041>\nendbfchar",
    );
    let text = converts(&page(&show("000300040005"), TYPE0, &map, DESCENDANT));
    assert!(text.contains('A'), "{text}");
}

#[test]
fn an_empty_entry_counts_as_an_entry_in_a_form_xobject_font() {
    let map = cmap(
        TWO_BYTE_CODES,
        "2 beginbfchar\n<0003> <>\n<0005> <0041>\nendbfchar",
    );
    let content = format!("{} /Fm1 Do|000300040005", show("0003"));
    let text = converts(&two_font_pdf(&content, &one_entry_map(), &map, true));
    assert!(text.contains('A'), "{text}");
}

#[test]
fn odd_length_and_lone_surrogate_starts_of_a_bfrange_refuse() {
    for (last, destination) in [("0001", "<004100>"), ("0001", "<D800>"), ("0002", "<D83D>")] {
        let map = cmap(
            TWO_BYTE_CODES,
            &format!("1 beginbfrange\n<0001> <{last}> {destination}\nendbfrange"),
        );
        let message = refused(TYPE0, &map, DESCENDANT, SHOW);
        assert!(
            message.contains("not UTF-16 text"),
            "{destination}: {message}"
        );
    }
}
