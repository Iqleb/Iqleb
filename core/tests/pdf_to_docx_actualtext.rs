use crate::common::utf16::utf16_hex;

use super::pdf_to_docx_support::{converted_xml, refusal, text_pdf_to_docx};

fn span(dictionary: &str, drawn: &str) -> String {
    format!("/Span {dictionary} BDC BT /F1 12 Tf 72 700 Td ({drawn}) Tj ET EMC")
}

#[test]
fn libreoffice_ligature_actual_text_converts() {
    let xml = converted_xml(&span(&format!("<</ActualText {}>>", utf16_hex("fi")), "fi"));
    assert!(xml.contains("fi"), "{xml}");
}

fn assert_once(xml: &str, text: &str, content: &str) {
    assert_eq!(xml.matches(text).count(), 1, "{content}: {xml}");
}

#[test]
fn actual_text_forms_keep_the_drawn_text_once() {
    for dictionary in [
        format!("<</ActualText {}>>", utf16_hex("replacement")),
        "<</ActualText (replacement)>>".to_string(),
        "<</ActualText (\\376\\377\\000r)>>".to_string(),
        "<</ActualText ()>>".to_string(),
        "<</ActualText <>>>".to_string(),
        "<</ActualText <FEFF>>>".to_string(),
        "<</ActualText (a \\) b)>>".to_string(),
        "<</ActualText (nested (parens) here)>>".to_string(),
        format!("<</MCID 3 /ActualText {}>>", utf16_hex("replacement")),
        format!("<</ActualText {} /MCID 3>>", utf16_hex("replacement")),
        "<< /ActualText (replacement) /Lang (en-US) /E (expansion) /Alt (alternative) /MCID 4 >>"
            .to_string(),
        "<</Alt (x)>>".to_string(),
        "<</E (x)>>".to_string(),
        "<</Lang (en-US)>>".to_string(),
        "<</Lang <656E>>>".to_string(),
        "<</ActualText#20 (x) /Lang (en)>>".replace("#20", ""),
    ] {
        let content = span(&dictionary, "drawn");
        let xml = converted_xml(&content);
        assert_once(&xml, "drawn", &content);
        assert!(!xml.contains("replacement"), "{content}: {xml}");
    }
}

#[test]
fn nested_actual_text_sequences_keep_the_drawn_text_once() {
    let content = format!(
        "/P <</MCID 0>> BDC /Span <</ActualText {}>> BDC BT /F1 12 Tf 72 700 Td (ab) Tj ET EMC \
         /Span <</ActualText (z) /Lang (en)>> BDC BT /F1 12 Tf 72 680 Td (cd) Tj ET EMC EMC",
        utf16_hex("zz")
    );
    let xml = converted_xml(&content);
    assert_once(&xml, "ab", &content);
    assert_once(&xml, "cd", &content);
    assert!(!xml.contains("zz"), "{xml}");
}

#[test]
fn actual_text_hex_digits_do_not_leak_into_the_output() {
    let content = span("<</ActualText <FEFF00660069>>>", "drawn");
    let xml = converted_xml(&content);
    assert!(!xml.contains("FEFF") && !xml.contains("0066"), "{xml}");
}

#[test]
fn unmodelled_keys_still_refuse_naming_the_key() {
    for (dictionary, key) in [
        ("<</ActualText (x) /OC 5 0 R>>", "/OC"),
        ("<</OC 5 0 R /ActualText (x)>>", "/OC"),
        ("<</ActualText (x) /K [1 2]>>", "/K"),
        ("<</ActualText (x) /ActualText (y)>>", "/ActualText"),
        ("<</Lang (en) /Lang (de)>>", "/Lang"),
        ("<</ActualText (x) /Unknown 1>>", "/Unknown"),
    ] {
        let message = refusal(&span(dictionary, "x"));
        assert!(
            message.contains("marked-content") && message.contains(key),
            "{dictionary}: {message}"
        );
    }
}

#[test]
fn hint_keys_need_a_string_value() {
    for dictionary in [
        "<</ActualText 5>>",
        "<</ActualText /Name>>",
        "<</ActualText [(x)]>>",
        "<</ActualText 1 0 R>>",
        "<</ActualText <</A (x)>> >>",
        "<</ActualText <</Lang (x)>> >>",
        "<</Lang <</Alt (y)>> /MCID 1>>",
        "<</ActualText>>",
        "<</Lang true>>",
        "<</Alt>>",
        "<</ActualText (x)",
        "<</ActualText (unterminated",
        "<</ActualText <FEFF0066",
        "<</ActualText (x) 5>>",
        "<</ActualText (x) (y)>>",
        "<<(ActualText) (x)>>",
        "<</MCID 0 (x)>>",
    ] {
        let message = refusal(&span(dictionary, "x"));
        assert!(
            message.contains("marked-content")
                || message.contains("unterminated")
                || message.contains("the PDF is damaged"),
            "{dictionary}: {message}"
        );
    }
}

#[test]
fn dictionaries_outside_bdc_still_refuse() {
    for content in [
        "<</ActualText (x)>> BMC BT /F1 12 Tf 72 700 Td (x) Tj ET EMC",
        "/Span <</ActualText (x)>> BDC BT /F1 12 Tf 72 700 Td [<</ActualText (x)>>] TJ ET EMC",
        "BT /F1 12 Tf 72 700 Td <</ActualText (x)>> Tj ET",
    ] {
        let message = refusal(content);
        assert!(message.contains("marked-content"), "{content}: {message}");
    }
}

#[test]
fn unbalanced_actual_text_sequences_behave_as_for_bmc() {
    let opened = "/Span <</ActualText (z)>> BDC ".repeat(3);
    let content = format!("{opened}BT /F1 12 Tf 72 700 Td (zzkept) Tj ET");
    let xml = converted_xml(&content);
    assert_once(&xml, "zzkept", &content);
    let closed = format!("BT /F1 12 Tf 72 700 Td (zzdone) Tj ET {}", "EMC ".repeat(3));
    let xml = converted_xml(&closed);
    assert_once(&xml, "zzdone", &closed);
}

#[test]
fn long_actual_text_strings_stay_linear() {
    let units = "0041".repeat(500_000);
    let content = span(&format!("<</ActualText <FEFF{units}>>>"), "drawn");
    let started = std::time::Instant::now();
    let xml = converted_xml(&content);
    assert_once(&xml, "drawn", "long hex");
    let literal = span(
        &format!("<</ActualText ({})>>", "A".repeat(1_000_000)),
        "drawn",
    );
    let xml = converted_xml(&literal);
    assert_once(&xml, "drawn", "long literal");
    assert!(started.elapsed().as_secs() < 30);
}

#[test]
fn many_distinct_hint_keys_in_one_dictionary_are_bounded() {
    let keys: String = (0..50_000).map(|index| format!("/K{index} (x) ")).collect();
    let message = refusal(&span(&format!("<</ActualText (x) {keys}>>"), "x"));
    assert!(message.contains("/K0"), "{message}");
}

#[test]
fn truncated_dictionaries_refuse_without_panicking() {
    let full = span("<</ActualText <FEFF00660069> /MCID 1 /Lang (en)>>", "x");
    for end in 0..full.find("BT").unwrap() {
        let _ = text_pdf_to_docx(&full[..end]);
    }
}

#[test]
fn refusal_names_what_each_key_expects() {
    let integer = refusal(&span("<</MCID (x)>>", "x"));
    assert!(
        integer.contains("/MCID value that is not a plain non-negative integer"),
        "{integer}"
    );
    let string = refusal(&span("<</ActualText 5>>", "x"));
    assert!(
        string.contains("/ActualText value that is not a string"),
        "{string}"
    );
}
