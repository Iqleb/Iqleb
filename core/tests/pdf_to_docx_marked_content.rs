use super::pdf_to_docx_support::{converted_xml, text_pdf_to_docx};

const MARKED_CONTENT_DEPTH_LIMIT: usize = 64;

fn refusal(content: &str) -> String {
    let message = super::pdf_to_docx_support::refusal(content);
    assert!(message.contains("marked-content"), "{content}: {message}");
    message
}

fn span_refusal(dictionary: &str) -> String {
    refusal(&format!(
        "/Span {dictionary} BDC BT /F1 12 Tf 72 700 Td (x) Tj ET EMC"
    ))
}

#[test]
fn libreoffice_tagged_text_converts() {
    let xml = converted_xml("/Artifact BMC q 0 0.028 595.275 841.861 re W* n EMC \
         /Preformatted#20Text<</MCID 0>>BDC q 0 0 0 rg BT 56.8 776.839 Td /F1 10 Tf (first line) Tj ET Q EMC \
         /Preformatted#20Text<</MCID 1>>BDC q 0 0 0 rg BT 56.8 750 Td /F1 10 Tf (second line) Tj ET Q EMC",
    );
    assert!(
        xml.contains("first line") && xml.contains("second line"),
        "{xml}"
    );
}

#[test]
fn word_nested_tagged_text_converts() {
    let xml = converted_xml("/P <</MCID 0>> BDC /Span <</MCID 1>> BDC BT /F1 11 Tf 72 700 Td (nested words) Tj ET EMC EMC \
         /P <</MCID 2 >>BDC BT /F1 11 Tf 72 680 Td (second paragraph) Tj ET EMC",
    );
    assert!(
        xml.contains("nested words") && xml.contains("second paragraph"),
        "{xml}"
    );
}

#[test]
fn mcid_sections_convert_like_bmc_sections() {
    let body = "BT /F1 12 Tf 72 700 Td (same text) Tj ET";
    let with_dictionary = converted_xml(&format!("/P <</MCID 7>> BDC {body} EMC"));
    let with_bmc = converted_xml(&format!("/P BMC {body} EMC"));
    assert_eq!(with_dictionary, with_bmc);
}

#[test]
fn mcid_accepts_every_u32_and_whitespace_layout() {
    for dictionary in [
        "<</MCID 0>>",
        "<<\n/MCID\r\n4294967295\n>>",
        "<< /MCID 007 >>",
        "<</M#43ID 5>>",
        "<</MCID 3% comment\n>>",
    ] {
        let xml = converted_xml(&format!(
            "/P {dictionary} BDC BT /F1 12 Tf 72 700 Td (kept) Tj ET EMC"
        ));
        assert!(xml.contains("kept"), "{dictionary}");
    }
}

#[test]
fn other_keys_refuse_naming_the_key() {
    for (dictionary, key) in [
        ("<</OC 5 0 R>>", "/OC"),
        ("<</Unknown 1>>", "/Unknown"),
        ("<</MCID 0 /Lang (en) /OC 5 0 R>>", "/OC"),
        ("<</Lang (en) /Unknown (x)>>", "/Unknown"),
        ("<</MCID 0 /K [1 2]>>", "/K"),
        ("<</MCID 0 /MCID 1>>", "/MCID"),
        ("<</MCIDX 0>>", "/MCIDX"),
    ] {
        let message = span_refusal(dictionary);
        assert!(message.contains(key), "{dictionary}: {message}");
    }
}

#[test]
fn malformed_or_non_integer_mcid_values_refuse() {
    for dictionary in [
        "<</MCID -1>>",
        "<</MCID +1>>",
        "<</MCID 1.5>>",
        "<</MCID 1.>>",
        "<</MCID 4294967296>>",
        "<</MCID 99999999999999999999999>>",
        "<</MCID 1 0 R>>",
        "<</MCID (1)>>",
        "<</MCID <31>>>",
        "<</MCID /Name>>",
        "<</MCID [1]>>",
        "<</MCID <</MCID 1>> >>",
        "<</MCID true>>",
        "<</MCID>>",
        "<<>>",
        "<<(MCID) 1>>",
        "<</MCID (>>) >>",
        "<</MCID 0",
        "<</MCID 0 >",
        "<</MCID 0 (>>)>>",
    ] {
        span_refusal(dictionary);
    }
}

#[test]
fn dictionaries_outside_bdc_refuse() {
    for content in [
        "<</MCID 0>> BT /F1 12 Tf 72 700 Td (x) Tj ET",
        "BT /F1 12 Tf 72 700 Td <</MCID 0>> (x) Tj ET",
        "/P <</MCID 0>> DP BT /F1 12 Tf 72 700 Td (x) Tj ET",
        "/P <</MCID 0>> BMC BT /F1 12 Tf 72 700 Td (x) Tj ET EMC",
        "<</MCID 0>> BDC BT /F1 12 Tf 72 700 Td (x) Tj ET EMC",
        "/P /Q <</MCID 0>> BDC BT /F1 12 Tf 72 700 Td (x) Tj ET EMC",
        "BT /F1 12 Tf 72 700 Td [<</MCID 0>> (x)] TJ ET",
        "/P [<</MCID 0>>] BDC BT /F1 12 Tf 72 700 Td (x) Tj ET EMC",
    ] {
        refusal(content);
    }
}

#[test]
fn marked_content_nesting_and_balance_behave_as_for_bmc() {
    for depth in [1usize, 32, 33, MARKED_CONTENT_DEPTH_LIMIT] {
        let open = "/P <</MCID 0>> BDC ".repeat(depth);
        let close = "EMC ".repeat(depth);
        let xml = converted_xml(&format!(
            "{open}BT /F1 12 Tf 72 700 Td (deep) Tj ET {close}"
        ));
        assert!(xml.contains("deep"), "{depth}");
    }
    let depth = MARKED_CONTENT_DEPTH_LIMIT + 1;
    refusal(&format!(
        "{}BT /F1 12 Tf 72 700 Td (deep) Tj ET {}",
        "/P <</MCID 0>> BDC ".repeat(depth),
        "EMC ".repeat(depth)
    ));
    let xml = converted_xml("EMC /P <</MCID 0>> BDC BT /F1 12 Tf 72 700 Td (open) Tj ET");
    assert!(xml.contains("open"));
    let xml = converted_xml("/P <</MCID 0>> BDC BT /F1 12 Tf 72 700 Td (a) Tj ET EMC EMC EMC BT /F1 12 Tf 72 680 Td (b) Tj ET",
    );
    assert!(xml.contains('a') && xml.contains('b'));
}

#[test]
fn non_utf8_key_names_refuse_instead_of_matching_a_known_key() {
    for bytes in [
        b"/\xFF\xFE".as_slice(),
        b"/\xFF\xFE\xFD\xFC",
        b"/MC\xC3\xC3",
    ] {
        let content = [
            b"/Span <<".as_slice(),
            bytes,
            b" 0>> BDC BT /F1 12 Tf 72 700 Td (x) Tj ET EMC",
        ]
        .concat();
        let message = text_pdf_to_docx(content).expect_err(&String::from_utf8_lossy(bytes));
        assert!(message.contains("marked-content"), "{message}");
        assert!(
            message.ends_with(&format!("found the key {}", String::from_utf8_lossy(bytes))),
            "{message}"
        );
    }
}

#[test]
fn repeated_key_refusal_names_the_key_in_the_sentence() {
    for (dictionary, key) in [
        ("<</MCID 0 /MCID 1>>", "/MCID"),
        ("<</ActualText (a) /ActualText (b)>>", "/ActualText"),
        ("<</Lang (en) /MCID 2 /Lang (de)>>", "/Lang"),
    ] {
        let message = span_refusal(dictionary);
        assert!(
            message.ends_with(&format!("found the key {key}")),
            "{dictionary}: {message}"
        );
    }
}

#[test]
fn key_refusals_start_the_found_clause_with_the_key_prefix() {
    for (dictionary, key) in [("<</OC 5 0 R>>", "/OC"), ("<</Unknown 1>>", "/Unknown")] {
        let message = span_refusal(dictionary);
        assert!(
            message.contains(&format!("before BDC: found the key {key}")),
            "{dictionary}: {message}"
        );
    }
}

#[test]
fn long_key_names_are_shown_cut_at_sixty_four_characters() {
    for length in [64usize, 65, 200] {
        let key = format!("/K{}", "a".repeat(length - 1));
        let message = span_refusal(&format!("<<{key} 0>>"));
        let shown: String = key.chars().take(64).collect();
        assert!(
            message.ends_with(&format!("found the key {shown}")),
            "{length}: {message}"
        );
    }
}

#[test]
fn dictionary_valued_hints_refuse_with_the_string_sentence() {
    for (dictionary, key) in [
        ("<</ActualText <<>> >>", "/ActualText"),
        ("<</Lang <</A (x)>> >>", "/Lang"),
        ("<</Alt <<", "/Alt"),
        ("<</E <</A 1>> >>", "/E"),
        ("<</MCID 0 /Lang <</Alt (y)>> >>", "/Lang"),
    ] {
        let message = span_refusal(dictionary);
        assert!(
            message.contains(&format!("found {key} value that is not a string")),
            "{dictionary}: {message}"
        );
    }
}
