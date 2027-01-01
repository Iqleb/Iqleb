use super::test_support::*;
use super::*;

const LAYER_PROPERTIES: &str = "/Properties << /MC0 6 0 R /MC1 7 0 R >>";

const OCG_7: &str = "<< /Type /OCG /Name (L7) >>";

fn layer_pdf(catalog: &str, resources: &str, extra: &[&str], content: &[u8]) -> Vec<u8> {
    let mut data = b"%PDF-1.4\n".to_vec();
    data.extend_from_slice(
        format!("1 0 obj\n<< /Type /Catalog /Pages 2 0 R {catalog} >>\nendobj\n").as_bytes(),
    );
    data.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");
    data.extend_from_slice(
        format!("3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> /XObject << /X1 10 0 R >> {resources} >> /Contents 4 0 R >>\nendobj\n").as_bytes(),
    );
    data.extend_from_slice(
        format!("4 0 obj\n<< /Length {} >>\nstream\n", content.len()).as_bytes(),
    );
    data.extend_from_slice(content);
    data.extend_from_slice(b"\nendstream\nendobj\n");
    data.extend_from_slice(
        b"5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n",
    );
    for (index, body) in extra.iter().enumerate() {
        data.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", index + 6).as_bytes());
    }
    data.extend_from_slice(b"xref\n0 1\n0000000000 65535 f \ntrailer\n<< /Size 20 /Root 1 0 R >>\nstartxref\n0\n%%EOF\n");
    data
}

fn layer_report(data: &[u8]) -> (String, Vec<String>) {
    let report = parse_pdf(data, &ProcessingLimits::default(), &WorkControl::default())
        .expect("layered PDF converts");
    let messages = report
        .document
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.construct == "optional content")
        .map(|diagnostic| diagnostic.message.clone())
        .collect();
    (format!("{:?}", report.document), messages)
}

fn shown_after(wrapped: &str) -> Vec<u8> {
    format!("{wrapped} BT /F1 12 Tf 72 680 Td (shown) Tj ET").into_bytes()
}

const HIDDEN_RUN: &str = "/OC /MC0 BDC BT /F1 12 Tf 72 700 Td (hidden layer) Tj ET EMC";

#[test]
fn text_in_a_switched_off_layer_is_not_converted_and_is_reported_once() {
    let data = layer_pdf(
        LAYER_OFF,
        LAYER_PROPERTIES,
        &[OCG_6, OCG_7],
        &shown_after(HIDDEN_RUN),
    );
    let (text, messages) = layer_report(&data);
    assert!(text.contains("shown") && !text.contains("hidden layer"));
    assert_eq!(messages.len(), 1);
    assert!(messages[0].contains("optional content"), "{}", messages[0]);
    assert!(messages[0].contains("page 1"), "{}", messages[0]);
}

#[test]
fn a_layer_that_is_on_keeps_its_text_without_a_warning() {
    let content = shown_after("/OC /MC1 BDC BT /F1 12 Tf 72 700 Td (visible layer) Tj ET EMC");
    let data = layer_pdf(LAYER_OFF, LAYER_PROPERTIES, &[OCG_6, OCG_7], &content);
    let (text, messages) = layer_report(&data);
    assert!(text.contains("visible layer") && text.contains("shown"));
    assert!(messages.is_empty());
}

#[test]
fn base_state_off_hides_every_layer_not_listed_in_on() {
    for (catalog, hidden) in [
        (
            "/OCProperties << /OCGs [6 0 R 7 0 R] /D << /BaseState /OFF >> >>",
            true,
        ),
        (
            "/OCProperties << /OCGs [6 0 R 7 0 R] /D << /BaseState /OFF /ON [6 0 R] >> >>",
            false,
        ),
        (
            "/OCProperties << /OCGs [6 0 R 7 0 R] /D << /BaseState /Unchanged >> >>",
            false,
        ),
        (
            "/OCProperties << /OCGs [6 0 R 7 0 R] /D << /BaseState /ON /OFF [7 0 R] >> >>",
            false,
        ),
    ] {
        let data = layer_pdf(
            catalog,
            LAYER_PROPERTIES,
            &[OCG_6, OCG_7],
            &shown_after(HIDDEN_RUN),
        );
        let (text, messages) = layer_report(&data);
        assert_eq!(!text.contains("hidden layer"), hidden, "{catalog}");
        assert_eq!(messages.len(), usize::from(hidden), "{catalog}");
    }
}

#[test]
fn nested_sequences_inside_a_hidden_layer_are_hidden_to_the_matching_emc() {
    let content = shown_after(
        "/OC /MC0 BDC /Span BMC BT /F1 12 Tf 72 700 Td (inner one) Tj ET EMC /OC /MC1 BDC BT /F1 12 Tf 72 690 Td (inner on layer) Tj ET EMC BT /F1 12 Tf 72 650 Td (still hidden) Tj ET EMC",
    );
    let data = layer_pdf(LAYER_OFF, LAYER_PROPERTIES, &[OCG_6, OCG_7], &content);
    let (text, messages) = layer_report(&data);
    assert!(text.contains("shown"));
    for hidden in ["inner one", "inner on layer", "still hidden"] {
        assert!(!text.contains(hidden), "{hidden}");
    }
    assert_eq!(messages.len(), 1);
    assert!(messages[0].starts_with("1 "), "{}", messages[0]);
}

#[test]
fn an_unclosed_or_stray_marked_content_sequence_does_not_hide_the_page() {
    let content = b"EMC BT /F1 12 Tf 72 700 Td (before) Tj ET /OC /MC1 BDC BT /F1 12 Tf 72 600 Td (open) Tj ET".to_vec();
    let data = layer_pdf(LAYER_OFF, LAYER_PROPERTIES, &[OCG_6, OCG_7], &content);
    let (text, messages) = layer_report(&data);
    assert!(text.contains("before") && text.contains("open"));
    assert!(messages.is_empty());
}

#[test]
fn membership_dictionaries_follow_their_visibility_policy() {
    let expected_hidden = |policy: &str, both_off: bool| match (policy, both_off) {
        ("/P /AllOn", _) => true,
        ("/P /AnyOn", false) => false,
        ("/P /AnyOn", true) => true,
        ("/P /AnyOff", _) => false,
        ("/P /AllOff", false) => true,
        ("/P /AllOff", true) => false,
        (_, false) => false,
        (_, true) => true,
    };
    for policy in ["/P /AllOn", "/P /AnyOn", "/P /AnyOff", "/P /AllOff", ""] {
        for both_off in [false, true] {
            let off = if both_off { "6 0 R 7 0 R" } else { "6 0 R" };
            let catalog = format!("/OCProperties << /OCGs [6 0 R 7 0 R] /D << /OFF [{off}] >> >>");
            let ocmd = format!("<< /Type /OCMD /OCGs [6 0 R 7 0 R] {policy} >>");
            let data = layer_pdf(
                &catalog,
                "/Properties << /MC0 8 0 R >>",
                &[OCG_6, OCG_7, &ocmd],
                &shown_after(HIDDEN_RUN),
            );
            let (text, messages) = layer_report(&data);
            let hidden = expected_hidden(policy, both_off);
            assert_eq!(
                !text.contains("hidden layer"),
                hidden,
                "{policy} {both_off}"
            );
            assert_eq!(messages.len(), usize::from(hidden), "{policy} {both_off}");
        }
    }
}

#[test]
fn a_membership_dictionary_with_one_group_or_none_is_evaluated() {
    for (ocmd, hidden) in [
        ("<< /Type /OCMD /OCGs 6 0 R >>", true),
        ("<< /Type /OCMD /OCGs 7 0 R >>", false),
        ("<< /Type /OCMD >>", false),
    ] {
        let data = layer_pdf(
            LAYER_OFF,
            "/Properties << /MC0 8 0 R >>",
            &[OCG_6, OCG_7, ocmd],
            &shown_after(HIDDEN_RUN),
        );
        let (text, _) = layer_report(&data);
        assert_eq!(!text.contains("hidden layer"), hidden, "{ocmd}");
    }
}

#[test]
fn unevaluable_layers_keep_the_text_and_warn() {
    let ve = "<< /Type /OCMD /OCGs [6 0 R] /VE [/Not 6 0 R] >>";
    let policy = "<< /Type /OCMD /OCGs [6 0 R] /P /Weird >>";
    let plain = "<< /Type /Other >>";
    let dangling = "<< /Type /OCMD /OCGs [99 0 R] >>";
    for (properties, extra) in [
        ("/Properties << /MC0 8 0 R >>", vec![OCG_6, OCG_7, ve]),
        ("/Properties << /MC0 8 0 R >>", vec![OCG_6, OCG_7, policy]),
        ("/Properties << /MC0 8 0 R >>", vec![OCG_6, OCG_7, plain]),
        ("/Properties << /MC0 8 0 R >>", vec![OCG_6, OCG_7, dangling]),
        ("/Properties << /MC0 99 0 R >>", vec![OCG_6, OCG_7]),
        ("/Properties << /Other 6 0 R >>", vec![OCG_6, OCG_7]),
        ("", vec![OCG_6, OCG_7]),
    ] {
        let data = layer_pdf(LAYER_OFF, properties, &extra, &shown_after(HIDDEN_RUN));
        let (text, messages) = layer_report(&data);
        assert!(text.contains("hidden layer"), "{properties} {extra:?}");
        assert_eq!(messages.len(), 1, "{properties} {extra:?}");
        assert!(messages[0].contains("optional content"), "{}", messages[0]);
    }
}

#[test]
fn images_and_forms_with_a_switched_off_oc_entry_are_skipped() {
    for xobject in [
        "<< /Type /XObject /Subtype /Form /OC 6 0 R /BBox [0 0 10 10] /Length 0 >>\nstream\n\nendstream",
        "<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /FlateDecode /OC 6 0 R /Length 1 >>\nstream\nx\nendstream",
    ] {
        let mut extra = vec![OCG_6, OCG_7, "<< >>", "<< >>"];
        extra.push(xobject);
        let content = shown_after("q 10 0 0 10 72 500 cm /X1 Do Q");
        let data = layer_pdf(LAYER_OFF, LAYER_PROPERTIES, &extra, &content);
        let report = parse_pdf(&data, &ProcessingLimits::default(), &WorkControl::default())
            .expect("hidden XObject is skipped");
        let constructs: Vec<_> = report
            .document
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.construct.as_str())
            .collect();
        assert_eq!(constructs, ["optional content"], "{xobject}");
    }
}

#[test]
fn images_inside_a_hidden_layer_are_skipped_without_inline_warnings() {
    let content = shown_after(
        "/OC /MC0 BDC q 10 0 0 10 72 500 cm BI /W 1 /H 1 /BPC 8 /CS /G ID \x01 EI Q /X1 Do EMC",
    );
    let data = layer_pdf(
        LAYER_OFF,
        LAYER_PROPERTIES,
        &[
            OCG_6,
            OCG_7,
            "<< >>",
            "<< >>",
            "<< /Subtype /Form /Length 0 >>\nstream\n\nendstream",
        ],
        &content,
    );
    let report = parse_pdf(&data, &ProcessingLimits::default(), &WorkControl::default())
        .expect("hidden images are skipped");
    let constructs: Vec<_> = report
        .document
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.construct.as_str())
        .collect();
    assert_eq!(constructs, ["optional content"]);
}

#[test]
fn optional_content_properties_without_off_layers_convert_like_plain_content() {
    let plain = layer_pdf(
        "",
        "",
        &[],
        b"BT /F1 12 Tf 72 700 Td (one) Tj ET BT /F1 12 Tf 72 680 Td (two) Tj ET",
    );
    let layered = layer_pdf(
        "/OCProperties << /OCGs [6 0 R] /D << /Order [6 0 R] >> >>",
        LAYER_PROPERTIES,
        &[OCG_6, OCG_7],
        b"/OC /MC0 BDC BT /F1 12 Tf 72 700 Td (one) Tj ET EMC /Span BMC BT /F1 12 Tf 72 680 Td (two) Tj ET EMC",
    );
    let (plain_text, _) = layer_report(&plain);
    let (layered_text, messages) = layer_report(&layered);
    assert_eq!(plain_text, layered_text);
    assert!(messages.is_empty());
}

#[test]
fn many_hidden_and_visible_sequences_are_one_warning_in_linear_time() {
    let mut content = Vec::new();
    for _ in 0..12_500 {
        content.extend_from_slice(b"/OC /MC0 BDC EMC /OC /MC1 BDC EMC ");
    }
    content.extend_from_slice(b"BT /F1 12 Tf 72 700 Td (kept) Tj ET");
    let data = layer_pdf(LAYER_OFF, LAYER_PROPERTIES, &[OCG_6, OCG_7], &content);
    let control = WorkControl::with_timeout(
        crate::document_security::CancellationToken::new(),
        std::time::Duration::from_secs(10),
    );
    let report =
        parse_pdf(&data, &ProcessingLimits::default(), &control).expect("many sequences convert");
    let messages: Vec<_> = report
        .document
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.construct == "optional content")
        .map(|diagnostic| diagnostic.message.clone())
        .collect();
    assert_eq!(messages.len(), 1);
    assert!(messages[0].starts_with("12500 "), "{}", messages[0]);
}

#[test]
fn a_hidden_layer_inside_an_mcid_section_stays_hidden() {
    let content = format!(
        "/P <</MCID 0>> BDC {HIDDEN_RUN} /Span <</MCID 1>> BDC BT /F1 12 Tf 72 680 Td (tagged shown) Tj ET EMC EMC"
    );
    let data = layer_pdf(
        LAYER_OFF,
        LAYER_PROPERTIES,
        &[OCG_6, OCG_7],
        content.as_bytes(),
    );
    let (text, messages) = layer_report(&data);
    assert!(text.contains("tagged shown") && !text.contains("hidden layer"));
    assert_eq!(messages.len(), 1);
}
