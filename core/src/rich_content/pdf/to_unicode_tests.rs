use super::test_support::*;
use super::*;

const SIMPLE_FONT: &str =
    "<< /Type /Font /Subtype /Type1 /BaseFont /KNEUFH+CMR10 /ToUnicode 6 0 R >>";

fn own_cmap(body: &str) -> String {
    format!(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CMapName /Test def\n1 begincodespacerange\n<00> <FF>\nendcodespacerange\n{body}\nendcmap\nCMapName currentdict /CMap defineresource pop\nend\nend"
    )
}

fn mapped(content: &str, body: &str) -> Vec<u8> {
    font_pdf(
        &format!("BT /F1 12 Tf 72 700 Td ({content}) Tj ET"),
        &[SIMPLE_FONT, &stream_object(&own_cmap(body))],
    )
}

#[test]
fn bfchar_and_bfrange_entries_convert_to_mapped_text() {
    let data = mapped(
        "\\001\\002\\003\\004",
        "1 beginbfchar\n<01> <0048>\nendbfchar\n1 beginbfrange\n<02> <04> <0061>\nendbfrange",
    );
    assert!(converts(&data).contains("Habc"));
}

#[test]
fn ligature_and_array_destinations_and_ascii_remap_convert() {
    let data = mapped(
        "\\013\\014ab",
        "2 beginbfchar\n<0B> <00660066>\n<0C> <FB01>\nendbfchar\n1 beginbfrange\n<61> <62> [<0058> <0059>]\nendbfrange",
    );
    let text = converts(&data);
    assert!(text.contains("ff\u{fb01}XY"), "{text}");
}

#[test]
fn to_unicode_wins_over_encoding_and_differences() {
    let font = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding << /Type /Encoding /Differences [97 /x] >> /ToUnicode 6 0 R >>";
    let data = font_pdf(
        "BT /F1 12 Tf 72 700 Td (a) Tj ET",
        &[
            font,
            &stream_object(&own_cmap("1 beginbfchar\n<61> <005A>\nendbfchar")),
        ],
    );
    assert!(converts(&data).contains('Z'));
}

fn refused(body: &str) -> String {
    refusal(&mapped("A", body))
}

#[test]
fn unreadable_maps_name_the_unsupported_part() {
    for (body, part) in [
        ("1 beginbfchar\n<0041> <0042>\nendbfchar", "codes longer than one byte"),
        ("1 beginbfrange\n<0000> <FFFF> <0000>\nendbfrange", "codes longer than one byte"),
        ("/Other usecmap", "usecmap"),
        ("1 beginbfchar\n<41> <D800>\nendbfchar", "not UTF-16 text"),
        ("1 beginbfchar\n<41> <00>\nendbfchar", "not UTF-16 text"),
        ("1 beginbfchar\n<41> <0042", "not UTF-16 text"),
        ("1 beginbfchar\n<41> <00420042004200420042004200420042004200420042004200420042004200420042>\nendbfchar", "not UTF-16 text"),
        ("1 beginbfrange\n<41> <42> <FFFF>\nendbfrange", "runs past U+FFFF"),
        ("1 beginbfchar\n<41> <0042>", "not a hexadecimal string"),
        ("1 beginbfchar\nzz <0042>\nendbfchar", "not a hexadecimal string"),
    ] {
        let message = refused(body);
        assert!(message.contains("CMR10") && message.contains(part), "{part}: {message}");
    }
}

#[test]
fn an_odd_digit_count_destination_names_the_digit_count() {
    for body in [
        "1 beginbfchar\n<41> <1F600>\nendbfchar",
        "1 beginbfchar\n<41> <4>\nendbfchar",
        "1 beginbfrange\n<41> <41> [<1F600>]\nendbfrange",
        "1 beginbfrange\n<41> <41> <1F600>\nendbfrange",
    ] {
        let message = refused(body);
        assert!(message.contains("not UTF-16 text"), "{body}: {message}");
        assert!(message.contains("odd digit count"), "{body}: {message}");
    }
    let message = refused("1 beginbfchar\n<41> <0048 00>\nendbfchar");
    assert!(!message.contains("odd digit count"), "{message}");
}

#[test]
fn a_code_the_map_does_not_define_refuses() {
    let message = refusal(&mapped("A", "1 beginbfchar\n<42> <0042>\nendbfchar"));
    assert!(
        message.contains("code 0x41") && message.contains("/ToUnicode"),
        "{message}"
    );
}

#[test]
fn a_reversed_range_defines_nothing() {
    let message = refusal(&mapped("A", "1 beginbfrange\n<42> <41> <0042>\nendbfrange"));
    assert!(message.contains("code 0x41"), "{message}");
}

#[test]
fn a_range_over_every_code_stays_inside_one_byte() {
    let data = mapped("\\000\\377", "1 beginbfrange\n<00> <FF> <0100>\nendbfrange");
    assert!(converts(&data).contains("\u{100}\u{1ff}"));
}

#[test]
fn a_map_that_is_not_a_stream_or_is_missing_refuses() {
    for font in [
        "<< /Type /Font /Subtype /Type1 /BaseFont /CMR10 /ToUnicode /Identity-H >>",
        "<< /Type /Font /Subtype /Type1 /BaseFont /CMR10 /ToUnicode 5 0 R >>",
        "<< /Type /Font /Subtype /Type1 /BaseFont /CMR10 /ToUnicode 99 0 R >>",
    ] {
        let data = font_pdf("BT /F1 12 Tf 72 700 Td (A) Tj ET", &[font]);
        assert!(refusal(&data).contains("not a stream"));
    }
}

#[test]
fn a_composite_font_with_a_map_still_refuses_as_composite() {
    let font = "<< /Type /Font /Subtype /Type0 /BaseFont /CMR10 /ToUnicode 6 0 R >>";
    let data = font_pdf(
        "BT /F1 12 Tf 72 700 Td (A) Tj ET",
        &[
            font,
            &stream_object(&own_cmap("1 beginbfchar\n<41> <0042>\nendbfchar")),
        ],
    );
    assert!(refusal(&data).contains("Type0 composite font"));
}

#[test]
fn ascii_text_is_read_through_the_map() {
    let data = mapped("A", "1 beginbfchar\n<41> <0042>\nendbfchar");
    let text = converts(&data);
    assert!(text.contains('B') && !text.contains('A'), "{text}");
}

#[test]
fn a_hostile_map_with_many_entries_and_huge_ranges_refuses_at_the_assignment_limit() {
    let mut body = String::from("100000 beginbfchar\n");
    for _ in 0..100_000 {
        body.push_str("<41> <0042>\n");
    }
    body.push_str("endbfchar\n50000 beginbfrange\n");
    for _ in 0..50_000 {
        body.push_str("<00> <FF> <0000>\n");
    }
    body.push_str("endbfrange");
    let error = document_text(&mapped("A", &body), &ProcessingLimits::default()).unwrap_err();
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
}

#[test]
fn a_map_is_charged_to_the_decoded_stream_budget() {
    let data = mapped("A", "1 beginbfchar\n<41> <0042>\nendbfchar");
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_all_stream_bytes = 100;
    let error = document_text(&data, &limits).unwrap_err();
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
}

#[test]
fn a_section_cut_off_by_the_end_of_the_stream_refuses() {
    let data = font_pdf(
        "BT /F1 12 Tf 72 700 Td (A) Tj ET",
        &[SIMPLE_FONT, &stream_object("1 beginbfchar\n<41> <0042>\n")],
    );
    assert!(refusal(&data).contains("never ends"));
}

#[test]
fn a_string_left_open_outside_a_section_refuses() {
    let message = refusal(&mapped("A", "(left open"));
    assert!(message.contains("unterminated string"), "{message}");
}

#[test]
fn a_destination_of_sixteen_utf16_units_is_kept_and_seventeen_refuse() {
    let sixteen = "0042".repeat(16);
    let data = mapped("A", &format!("1 beginbfchar\n<41> <{sixteen}>\nendbfchar"));
    assert!(converts(&data).contains(&"B".repeat(16)));
    let message = refusal(&mapped(
        "A",
        &format!("1 beginbfchar\n<41> <{sixteen}0042>\nendbfchar"),
    ));
    assert!(message.contains("not UTF-16 text"), "{message}");
}

fn reference_traversals_needed(data: &[u8]) -> u64 {
    (1..64)
        .find(|limit| {
            let mut limits = ProcessingLimits::default();
            limits.pdf.max_reference_traversals = *limit;
            document_text(data, &limits).is_ok()
        })
        .expect("converts within 64 traversals")
}

#[test]
fn a_later_bfchar_entry_for_the_same_code_replaces_the_earlier_one() {
    let data = mapped("A", "2 beginbfchar\n<41> <0042>\n<41> <0043>\nendbfchar");
    let text = converts(&data);
    assert!(text.contains('C') && !text.contains('B'), "{text}");
}

#[test]
fn a_codespace_range_that_ends_in_two_bytes_is_not_enforced_for_a_simple_font() {
    let data = mapped(
        "A",
        "1 begincodespacerange\n<00> <FFFF>\nendcodespacerange\n1 beginbfchar\n<41> <0042>\nendbfchar",
    );
    assert!(converts(&data).contains('B'));
}

#[test]
fn a_range_destination_of_one_byte_refuses() {
    let message = refused("1 beginbfrange\n<41> <42> <42>\nendbfrange");
    assert!(message.contains("not UTF-16 text"), "{message}");
}

#[test]
fn reading_the_map_takes_one_reference_traversal() {
    let plain = font_pdf(
        "BT /F1 12 Tf 72 700 Td (A) Tj ET",
        &["<< /Type /Font /Subtype /Type1 /BaseFont /CMR10 >>"],
    );
    let map = mapped("A", "1 beginbfchar\n<41> <0042>\nendbfchar");
    assert_eq!(
        reference_traversals_needed(&map),
        reference_traversals_needed(&plain) + 1
    );
}

#[test]
fn a_map_in_an_unsupported_filter_refuses_as_a_stream_it_cannot_decode() {
    let lzw = "<< /Filter /LZWDecode /Length 3 >>\nstream\nabc\nendstream";
    let data = font_pdf("BT /F1 12 Tf 72 700 Td (A) Tj ET", &[SIMPLE_FONT, lzw]);
    assert!(refusal(&data).contains("a /ToUnicode map with a stream Iqleb cannot decode"));
}

#[test]
fn destinations_xml_cannot_carry_are_removed_with_a_warning_and_a_line_feed_stays() {
    let body = "6 beginbfchar\n<41> <0000>\n<42> <0007>\n<43> <000A>\n<44> <FFFE>\n<45> <FFFF>\n<46> <0058>\nendbfchar";
    let report = parse_pdf(
        &mapped("ABCDEF", body),
        &ProcessingLimits::default(),
        &WorkControl::default(),
    )
    .expect("converts");
    let text = format!("{:?}", report.document.pages);
    assert!(text.contains("text: \"\\nX\""), "{text}");
    let messages = report
        .document
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.clone())
        .collect::<Vec<_>>()
        .join("\n");
    for removed in ["U+0000", "U+0007", "U+FFFE", "U+FFFF"] {
        assert!(messages.contains(removed), "{removed}: {messages}");
    }
    assert!(!messages.contains("U+000A"), "{messages}");
}

#[test]
fn the_assignment_limit_is_exactly_two_to_the_twentieth() {
    let ranges = |count: usize| {
        let mut body = format!("{count} beginbfrange\n");
        for _ in 0..count {
            body.push_str("<00> <FF> <0100>\n");
        }
        body.push_str("endbfrange");
        mapped("A", &body)
    };
    assert!(converts(&ranges(4_096)).contains('\u{141}'));
    let error = document_text(&ranges(4_097), &ProcessingLimits::default()).unwrap_err();
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
}

#[test]
fn an_odd_digit_count_in_a_code_pads_a_zero_low_digit() {
    let data = mapped("\\240", "1 beginbfchar\n<A> <0048>\nendbfchar");
    assert!(converts(&data).contains('H'));
}

#[test]
fn whitespace_inside_a_code_and_a_destination_is_ignored() {
    let data = mapped("A", "1 beginbfchar\n<4\n1> <00 5\t8>\nendbfchar");
    assert!(converts(&data).contains('X'));
}
