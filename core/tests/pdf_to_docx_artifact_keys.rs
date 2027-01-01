use super::pdf_to_docx_support::{converted_xml, refusal};

const MARKED_CONTENT_DEPTH_LIMIT: usize = 64;

fn artifact(dictionary: &str) -> String {
    format!("/Artifact {dictionary} BDC BT /F1 12 Tf 72 700 Td (drawn) Tj ET EMC")
}

fn assert_refuses_naming(dictionary: &str, key: &str) {
    let message = refusal(&artifact(dictionary));
    assert!(
        message.contains("marked-content") && message.contains(key),
        "{dictionary}: {message}"
    );
}

#[test]
fn chromium_header_and_footer_sections_convert_with_the_text_once() {
    let content = "/Artifact <</Type /Pagination /Subtype /Header >> BDC \
         BT /F1 9 Tf 20 770 Td (page header words) Tj ET EMC \
         /P <</MCID 0>> BDC BT /F1 12 Tf 72 700 Td (body words) Tj ET EMC \
         /Artifact <</Type /Pagination /Subtype /Footer>>BDC \
         BT /F1 9 Tf 20 20 Td (page footer words) Tj ET EMC \
         /Artifact <</Type /Pagination>> BDC BT /F1 9 Tf 300 8 Td (page 1) Tj ET EMC";
    let xml = converted_xml(content);
    for text in [
        "page header words",
        "body words",
        "page footer words",
        "page 1",
    ] {
        assert_eq!(xml.matches(text).count(), 1, "{text}: {xml}");
    }
    for name in ["Pagination", "Header", "Footer"] {
        assert!(!xml.contains(name), "{name}: {xml}");
    }
}

#[test]
fn classification_keys_convert_exactly_like_bmc() {
    let body = "BT /F1 12 Tf 72 700 Td (same text) Tj ET";
    let plain = converted_xml(&format!("/Artifact BMC {body} EMC"));
    for dictionary in [
        "<</Type /Pagination>>",
        "<</Type/Pagination/Subtype/Header>>",
        "<</Type /Pagination /Subtype /Footer>>",
        "<</Type /Pagination /Subtype /Watermark>>",
        "<</Type /Layout>>",
        "<</Type /Page>>",
        "<</Type /Anything#20Else>>",
        "<</Subtype /Whatever>>",
        "<</Type / >>",
        "<</Type /Pagination % note\n /Subtype /Header>>",
        "<</BBox [0 0 612 792]>>",
        "<</BBox [0 0 612 792] /Attached [/Top /Bottom]>>",
        "<</BBox [0.5 -1 +2 .5 3. 4 5 6]>>",
        "<</BBox []>>",
        "<</Attached [/Top]>>",
        "<</Attached []>>",
        "<</Type /Pagination /Subtype /Header /BBox [0 0 1 1] /Attached [/Top] /MCID 3 /ActualText (x)>>",
        "<</Sub#74ype /Header>>",
    ] {
        let xml = converted_xml(&format!("/Artifact {dictionary} BDC {body} EMC"));
        assert_eq!(xml, plain, "{dictionary}");
    }
}

#[test]
fn eight_elements_and_sixty_four_characters_are_the_ceiling() {
    let name = format!("/{}", "n".repeat(64));
    for dictionary in [
        format!("<</Type {name}>>"),
        "<</BBox [1 2 3 4 5 6 7 8]>>".to_string(),
        "<</Attached [/A /B /C /D /E /F /G /H]>>".to_string(),
        format!("<</Attached [{name}]>>"),
        format!("<</BBox [{}]>>", "9".repeat(64)),
    ] {
        let xml = converted_xml(&artifact(&dictionary));
        assert!(xml.contains("drawn"), "{dictionary}");
    }
    let long = format!("/{}", "n".repeat(65));
    for (dictionary, key) in [
        (format!("<</Type {long}>>"), "/Type"),
        (format!("<</Subtype {long}>>"), "/Subtype"),
        ("<</BBox [1 2 3 4 5 6 7 8 9]>>".to_string(), "/BBox"),
        (
            "<</Attached [/A /B /C /D /E /F /G /H /I]>>".to_string(),
            "/Attached",
        ),
        (format!("<</Attached [{long}]>>"), "/Attached"),
        (format!("<</BBox [{}]>>", "9".repeat(65)), "/BBox"),
    ] {
        assert_refuses_naming(&dictionary, key);
    }
}

#[test]
fn classification_values_of_the_wrong_shape_refuse_naming_the_key() {
    for (dictionary, key) in [
        ("<</Type 1>>", "/Type"),
        ("<</Type (Pagination)>>", "/Type"),
        ("<</Type <50>>>", "/Type"),
        ("<</Type [/A]>>", "/Type"),
        ("<</Type <</A /B>>>>", "/Type"),
        ("<</Type 5 0 R>>", "/Type"),
        ("<</Type true>>", "/Type"),
        ("<</Type>>", "/Type"),
        ("<</Subtype (Header)>>", "/Subtype"),
        ("<</Subtype [/Header]>>", "/Subtype"),
        ("<</BBox 5>>", "/BBox"),
        ("<</BBox /Name>>", "/BBox"),
        ("<</BBox (x)>>", "/BBox"),
        ("<</BBox [a]>>", "/BBox"),
        ("<</BBox [/A]>>", "/BBox"),
        ("<</BBox [(x)]>>", "/BBox"),
        ("<</BBox [0 0 1 true]>>", "/BBox"),
        ("<</BBox [0 0 1 0 R]>>", "/BBox"),
        ("<</BBox [[1]]>>", "/BBox"),
        ("<</BBox [<</A 1>>]>>", "/BBox"),
        ("<</BBox [1e5]>>", "/BBox"),
        ("<</BBox [inf]>>", "/BBox"),
        ("<</BBox [+]>>", "/BBox"),
        ("<</BBox [-]>>", "/BBox"),
        ("<</BBox [.]>>", "/BBox"),
        ("<</BBox [+.]>>", "/BBox"),
        ("<</BBox [1.2.3]>>", "/BBox"),
        ("<</BBox [1-2]>>", "/BBox"),
        ("<</BBox [1+2]>>", "/BBox"),
        ("<</BBox [--1]>>", "/BBox"),
        ("<</BBox [1 2 -]>>", "/BBox"),
        ("<</BBox 5 ]>>", "/BBox"),
        ("<</BBox /Name ]>>", "/BBox"),
        ("<</Attached /Top ]>>", "/Attached"),
        ("<</Attached 5 ]>>", "/Attached"),
        ("<</BBox [1 2", "/BBox"),
        ("<</BBox [1 2>>", "/BBox"),
        ("<</BBox>>", "/BBox"),
        ("<</Attached [1]>>", "/Attached"),
        ("<</Attached [(Top)]>>", "/Attached"),
        ("<</Attached [/Top 1 0 R]>>", "/Attached"),
        ("<</Attached [[/Top]]>>", "/Attached"),
        ("<</Attached /Top>>", "/Attached"),
    ] {
        assert_refuses_naming(dictionary, key);
    }
}

#[test]
fn a_bad_element_in_an_unterminated_array_refuses_naming_the_array_key() {
    for (dictionary, key) in [
        ("<</BBox [x /Type /A>>", "/BBox"),
        ("<</BBox [(s) /Type /A>>", "/BBox"),
        ("<</BBox [0 0 /Type /A>>", "/BBox"),
        ("<</Attached [5 /Subtype /B>>", "/Attached"),
        ("<</Attached [(s) /Subtype /B>>", "/Attached"),
        ("<</Attached [/Top 1 /Subtype /B>>", "/Attached"),
        ("<</BBox [0 0 0 0 0 0 0 0 x /Type /A>>", "/BBox"),
        ("<</BBox [0 0 0 0 0 0 0 0 (s) /Subtype /B>>", "/BBox"),
        ("<</BBox [0 0 0 0 0 0 0 0 /N /Type /A>>", "/BBox"),
        (
            "<</Attached [/a /b /c /d /e /f /g /h null /Type /A>>",
            "/Attached",
        ),
        (
            "<</Attached [/a /b /c /d /e /f /g /h 5 /Type /A>>",
            "/Attached",
        ),
        (
            "<</Attached [/a /b /c /d /e /f /g /h (s) /Subtype /B>>",
            "/Attached",
        ),
    ] {
        let message = refusal(&artifact(dictionary));
        assert!(
            message.contains(&format!("found {key} value that is not an array")),
            "{dictionary}: {message}"
        );
    }
}

#[test]
fn value_refusals_state_the_expected_shape_of_each_classification_key() {
    for (dictionary, sentence) in [
        (
            "<</Type 1>>",
            "found /Type value that is not a name of at most 64 characters",
        ),
        (
            "<</Subtype (Header)>>",
            "found /Subtype value that is not a name of at most 64 characters",
        ),
        (
            "<</BBox [a]>>",
            "found /BBox value that is not an array of at most 8 numbers",
        ),
        (
            "<</Attached [1]>>",
            "found /Attached value that is not an array of at most 8 names of at most 64 characters",
        ),
    ] {
        let message = refusal(&artifact(dictionary));
        assert!(message.ends_with(sentence), "{dictionary}: {message}");
    }
}

#[test]
fn repeated_and_unknown_keys_still_refuse() {
    for (dictionary, key) in [
        ("<</Type /A /Type /B>>", "/Type"),
        ("<</Type /A /Subtype /B /Subtype /C>>", "/Subtype"),
        ("<</BBox [] /BBox []>>", "/BBox"),
        ("<</Attached [] /Attached []>>", "/Attached"),
        ("<</Type /Pagination /Unknown /X>>", "/Unknown"),
        ("<</Type /Pagination /Contents 5 0 R>>", "/Contents"),
        ("<</Type /Pagination /OC 5 0 R>>", "/OC"),
        ("<</Types /Pagination>>", "/Types"),
        ("<</BBoxes [0 0 1 1]>>", "/BBoxes"),
    ] {
        assert_refuses_naming(dictionary, key);
    }
}

#[test]
fn classification_keys_do_not_widen_the_other_refusals() {
    for content in [
        "<</Type /Pagination>> BT /F1 12 Tf 72 700 Td (x) Tj ET",
        "/Artifact <</Type /Pagination>> BMC BT /F1 12 Tf 72 700 Td (x) Tj ET EMC",
        "/Artifact <</Type /Pagination>> DP BT /F1 12 Tf 72 700 Td (x) Tj ET",
        "BT /F1 12 Tf 72 700 Td [<</Type /Pagination>> (x)] TJ ET",
        "/Artifact [<</Type /Pagination>>] BDC BT /F1 12 Tf 72 700 Td (x) Tj ET EMC",
    ] {
        let message = refusal(content);
        assert!(message.contains("marked-content"), "{content}: {message}");
    }
}

#[test]
fn hostile_classification_values_stay_bounded() {
    let many_keys: String = (0..100_000).map(|_| "/Type /A ".to_string()).collect();
    assert_refuses_naming(&format!("<<{many_keys}>>"), "/Type");
    let many_elements = "0 ".repeat(100_000);
    assert_refuses_naming(&format!("<</BBox [{many_elements}]>>"), "/BBox");
    assert_refuses_naming(
        &format!("<</Attached [{}]>>", "/A ".repeat(100_000)),
        "/Attached",
    );
    assert_refuses_naming(&format!("<</Type /{}>>", "n".repeat(1_000_000)), "/Type");
    assert_refuses_naming(&format!("<</BBox [{}]>>", "[".repeat(100_000)), "/BBox");
    let nested = |depth: usize| {
        format!(
            "{}BT /F1 12 Tf 72 700 Td (deep) Tj ET {}",
            "/Artifact <</Type /Pagination>> BDC ".repeat(depth),
            "EMC ".repeat(depth)
        )
    };
    assert!(converted_xml(&nested(MARKED_CONTENT_DEPTH_LIMIT)).contains("deep"));
    assert!(refusal(&nested(MARKED_CONTENT_DEPTH_LIMIT + 1)).contains("marked-content"));
}
