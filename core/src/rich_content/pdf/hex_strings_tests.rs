use super::test_support::*;
use super::*;

const SUBSET_FONT: &str = "<< /Type /Font /Subtype /TrueType /BaseFont /BAAAAA+LiberationSerif /FirstChar 0 /LastChar 4 /Widths [500 722 444 278 500] /ToUnicode 6 0 R >>";

fn hello_map() -> String {
    cmap(
        ONE_BYTE_CODES,
        "4 beginbfchar\n<01> <0048>\n<02> <0065>\n<03> <006C>\n<04> <006F>\nendbfchar",
    )
}

fn page(content: &str) -> Vec<u8> {
    font_pdf(content, &[SUBSET_FONT, &hello_map()])
}

#[test]
fn a_hex_string_in_a_font_with_a_map_reads_through_the_map() {
    let text = converts(&page("BT 56.8 776.839 Td /F1 10 Tf<0102030304>Tj ET"));
    assert!(text.contains("Hello"), "{text}");
}

#[test]
fn hex_strings_in_a_kerned_array_read_through_the_map() {
    let text = converts(&page(
        "BT /F1 10 Tf 72 700 Td [<0102> -20 <03 03 04>] TJ ET",
    ));
    assert!(text.contains("Hello"), "{text}");
}

#[test]
fn a_hex_string_reads_like_the_literal_bytes_in_a_standard_encoding() {
    let data = font_pdf(
        "BT /F1 12 Tf 72 700 Td <48656c6c6f20776f726c64> Tj ET",
        &[HELVETICA_WIN_ANSI],
    );
    assert!(converts(&data).contains("Hello world"));
    let accent = font_pdf(
        "BT /F1 12 Tf 72 700 Td <636166E9> Tj ET",
        &[HELVETICA_WIN_ANSI],
    );
    assert!(converts(&accent).contains("café"));
}

#[test]
fn a_hex_string_in_a_font_with_neither_encoding_nor_map_names_the_font() {
    let font = "<< /Type /Font /Subtype /TrueType /BaseFont /BAAAAA+Mystery /FirstChar 0 /LastChar 1 /Widths [500 500] >>";
    let data = font_pdf("BT /F1 12 Tf 72 700 Td <0102> Tj ET", &[font]);
    let message = refusal(&data);
    assert!(
        message.contains("Mystery") && message.contains("hex"),
        "{message}"
    );
}

fn plain(content: &str) -> Vec<u8> {
    font_pdf(content, &[HELVETICA_WIN_ANSI])
}

#[test]
fn whitespace_inside_a_hex_string_is_ignored() {
    let text = converts(&plain("BT /F1 12 Tf 72 700 Td <48 65\n6c\t6C 6f> Tj ET"));
    assert!(text.contains("Hello"), "{text}");
}

#[test]
fn a_last_odd_digit_stands_for_a_zero_low_digit() {
    let text = converts(&plain("BT /F1 12 Tf 72 700 Td <48 65 6C 6C 6F 4> Tj ET"));
    assert!(text.contains("Hello@"), "{text}");
}

#[test]
fn an_empty_hex_string_draws_nothing_and_a_literal_still_does() {
    let text = converts(&plain("BT /F1 12 Tf 72 700 Td <> Tj (Hi) Tj ET"));
    assert!(text.contains("Hi"), "{text}");
}

#[test]
fn a_hex_string_and_the_same_literal_convert_to_the_same_document() {
    let hex = converts(&plain(
        "BT /F1 12 Tf 72 700 Td [<4865> -250 <6C6c6F>] TJ ET",
    ));
    let literal = converts(&plain("BT /F1 12 Tf 72 700 Td [(He) -250 (llo)] TJ ET"));
    assert_eq!(hex, literal);
}

#[test]
fn a_character_that_is_not_a_hex_digit_is_malformed() {
    for content in [
        "BT /F1 12 Tf <48G5> Tj ET",
        "BT /F1 12 Tf <48-5> Tj ET",
        "BT /F1 12 Tf <48(5> Tj ET",
        "BT /F1 12 Tf <4865 Tj ET",
        "BT /F1 12 Tf <4865",
    ] {
        let error = parse_pdf(
            &plain(content),
            &ProcessingLimits::default(),
            &WorkControl::default(),
        )
        .expect_err(content);
        assert_eq!(error.code(), SafetyCode::Malformed, "{content}");
        assert!(
            error.detail().contains("hex"),
            "{content}: {}",
            error.detail()
        );
    }
}

#[test]
fn a_hex_string_of_4097_bytes_exceeds_the_string_limit_and_4096_fits() {
    let fits = format!("BT /F1 12 Tf 72 700 Td <{}> Tj ET", "41".repeat(4_096));
    assert!(converts(&plain(&fits)).contains("AAAA"));
    let over = format!("BT /F1 12 Tf 72 700 Td <{}> Tj ET", "41".repeat(4_097));
    let error = parse_pdf(
        &plain(&over),
        &ProcessingLimits::default(),
        &WorkControl::default(),
    )
    .expect_err("one byte too many");
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
}

#[test]
fn hex_digits_count_toward_the_decoded_text_budget() {
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_text_bytes = 4;
    let error = parse_pdf(
        &plain("BT /F1 12 Tf 72 700 Td <4142434445> Tj ET"),
        &limits,
        &WorkControl::default(),
    )
    .expect_err("five bytes against a four byte budget");
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
}

#[test]
fn a_dictionary_in_a_marked_content_sequence_still_does_not_read_as_a_hex_string() {
    let data = plain("/Span <</OC 5 0 R>> BDC BT /F1 12 Tf 72 700 Td (A) Tj ET EMC");
    assert!(refusal(&data).contains("marked-content property dictionaries"));
}

#[test]
fn a_hex_string_inside_an_array_in_an_array_is_bounded_like_a_literal() {
    let nested = format!("{}<41>{}", "[".repeat(40), "]".repeat(40));
    let data = plain(&format!("BT /F1 12 Tf 72 700 Td {nested} TJ ET"));
    let error = parse_pdf(&data, &ProcessingLimits::default(), &WorkControl::default())
        .expect_err("array nesting");
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
}

#[test]
fn a_hex_string_with_bytes_above_ascii_reads_through_the_encoding_not_as_utf8() {
    let data = plain("BT /F1 12 Tf 72 700 Td <C3A9> Tj ET");
    assert!(converts(&data).contains("Ã©"));
}

#[test]
fn the_apostrophe_and_quote_operators_take_hex_strings() {
    let data = plain("BT /F1 12 Tf 14 TL 72 700 Td <4162> ' 0 0 <4364> \" ET");
    let text = converts(&data);
    assert!(text.contains("Ab") && text.contains("Cd"), "{text}");
}

#[test]
fn a_hex_string_in_a_font_with_a_map_that_misses_the_code_refuses_with_the_code() {
    let message = refusal(&page("BT /F1 10 Tf 72 700 Td <0105> Tj ET"));
    assert!(
        message.contains("code 0x05") && message.contains("LiberationSerif"),
        "{message}"
    );
}

#[test]
fn a_hex_string_in_an_undeclared_font_refuses_even_when_every_byte_is_ascii() {
    let font = "<< /Type /Font /Subtype /TrueType /BaseFont /BAAAAA+Mystery >>";
    let data = font_pdf("BT /F1 12 Tf 72 700 Td <48656c6c6f> Tj ET", &[font]);
    let message = refusal(&data);
    assert!(
        message.contains("Mystery") && message.contains("hex string"),
        "{message}"
    );
    let literal = font_pdf("BT /F1 12 Tf 72 700 Td (Hello) Tj ET", &[font]);
    assert!(converts(&literal).contains("Hello"));
}

#[test]
fn a_hex_string_in_a_font_with_an_unreadable_encoding_refuses() {
    let font =
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /MacExpertEncoding >>";
    let data = font_pdf("BT /F1 12 Tf 72 700 Td <4142> Tj ET", &[font]);
    assert!(refusal(&data).contains("Helvetica"));
}

#[test]
fn a_hex_string_in_a_symbol_font_reads_like_the_literal() {
    let hex = converts(&font_pdf(
        "BT /F1 12 Tf 72 700 Td <61> Tj ET",
        &[SYMBOL_FONT],
    ));
    let literal = converts(&font_pdf(
        "BT /F1 12 Tf 72 700 Td (a) Tj ET",
        &[SYMBOL_FONT],
    ));
    assert_eq!(hex, literal);
    assert!(hex.contains('α'));
}

#[test]
fn a_last_odd_digit_counts_toward_the_string_limit() {
    let over = format!("BT /F1 12 Tf 72 700 Td <{}4> Tj ET", "41".repeat(4_096));
    let error = parse_pdf(
        &plain(&over),
        &ProcessingLimits::default(),
        &WorkControl::default(),
    )
    .expect_err("4,097 bytes");
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
}

#[test]
fn a_cancelled_control_stops_a_hex_string_before_it_is_scanned() {
    let cancelled = WorkControl::default();
    cancelled.cancellation().cancel();
    let live = WorkControl::default();
    let mut budget = PdfBudget::new(ProcessingLimits::default().pdf, &live);
    let mut lexer = Lexer {
        bytes: b"<4142>",
        position: 0,
    };
    let Err(error) = lexer.hex_text(&mut budget, &cancelled) else {
        panic!("a cancelled conversion stops inside the string");
    };
    assert_eq!(error.code(), SafetyCode::Cancelled);
    assert_eq!(lexer.position, 1);
}
