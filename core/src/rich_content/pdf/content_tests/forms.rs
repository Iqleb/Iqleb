use super::*;

const FORM_TEXT: &str = "BT /F1 12 Tf 72 700 Td (text inside the form) Tj ET";

fn form_error(data: &[u8], limits: &ProcessingLimits) -> SafetyError {
    parse_pdf(data, limits, &timed_control()).expect_err("form PDF refuses")
}

fn nested_forms(depth: usize, fan_out: usize) -> Vec<u8> {
    let mut extra = Vec::new();
    for level in 0..depth {
        let content = if level + 1 == depth {
            FORM_TEXT.to_owned()
        } else {
            "/Next Do ".repeat(fan_out)
        };
        let resources = form_resources(&format!("/Next {} 0 R", level + 7));
        extra.push(form_object(&resources, content.as_bytes()));
    }
    form_pdf("", "/Fm1 6 0 R", b"/Fm1 Do", &extra)
}

#[test]
fn text_drawn_through_a_form_is_converted_next_to_page_text() {
    let document = form_document(&one_form_pdf(
        "BT /F1 12 Tf 72 740 Td (page text) Tj ET /Fm1 Do",
        "",
        FORM_TEXT,
    ));
    let text = format!("{document:?}");
    assert!(text.contains("page text") && text.contains("text inside the form"));
    assert!(
        document.diagnostics.is_empty(),
        "{:?}",
        document.diagnostics
    );
}

#[test]
fn a_page_whose_only_text_is_in_a_form_converts() {
    let document = form_document(&one_form_pdf("/Fm1 Do", "", FORM_TEXT));
    assert!(format!("{document:?}").contains("text inside the form"));
    assert!(
        document.diagnostics.is_empty(),
        "{:?}",
        document.diagnostics
    );
}

#[test]
fn a_form_matrix_and_the_current_transform_place_form_text_like_direct_text() {
    let form = one_form_pdf(
        "q 2 0 0 2 10 20 cm /Fm1 Do Q",
        "/Matrix [1 0 0 1 36 -50]",
        "BT /F1 12 Tf 72 700 Td (moved) Tj ET",
    );
    let direct = form_pdf(
        "",
        "/Fm1 6 0 R",
        b"q 2 0 0 2 10 20 cm BT /F1 12 Tf 108 650 Td (moved) Tj ET Q",
        &[],
    );
    let (form, direct) = (form_document(&form), form_document(&direct));
    assert_eq!(form.pages, direct.pages);
}

#[test]
fn a_form_reads_its_own_font_resources() {
    let form = form_object(
        "/Resources << /Font << /F1 7 0 R >> >>",
        b"BT /F1 12 Tf 72 700 Td (caf\\216) Tj ET",
    );
    let font =
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman /Encoding /MacRomanEncoding >>"
            .to_vec();
    let data = form_pdf("", "/Fm1 6 0 R", b"/Fm1 Do", &[form, font]);
    assert!(format!("{:?}", form_document(&data)).contains("café"));
}

#[test]
fn a_form_font_the_importer_cannot_decode_refuses_naming_it() {
    let form = form_object(
        "/Resources << /Font << /F1 7 0 R >> >>",
        b"BT /F1 12 Tf 72 700 Td (x) Tj ET",
    );
    let font = b"<< /Type /Font /Subtype /Type0 /BaseFont /Mystery >>".to_vec();
    let data = form_pdf("", "/Fm1 6 0 R", b"/Fm1 Do", &[form, font]);
    let error = form_error(&data, &ProcessingLimits::default());
    assert!(error.to_string().contains("Mystery"), "{error}");
}

#[test]
fn forms_nest_four_deep_and_a_fifth_level_refuses() {
    let document = form_document(&nested_forms(4, 1));
    assert!(format!("{document:?}").contains("text inside the form"));
    let error = form_error(&nested_forms(5, 1), &ProcessingLimits::default());
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    assert!(error.to_string().contains("Form XObject"), "{error}");
    assert_eq!(error.limit_value(), Some(4));
}

#[test]
fn a_form_that_draws_itself_or_a_cycle_of_forms_refuses() {
    let own = form_pdf(
        "",
        "/Fm1 6 0 R",
        b"/Fm1 Do",
        &[form_object(&form_resources("/Fm1 6 0 R"), b"/Fm1 Do")],
    );
    let cycle = form_pdf(
        "",
        "/Fm1 6 0 R",
        b"/Fm1 Do",
        &[
            form_object(&form_resources("/Fm1 7 0 R"), b"/Fm1 Do"),
            form_object(&form_resources("/Fm1 6 0 R"), b"/Fm1 Do"),
        ],
    );
    for data in [own, cycle] {
        let error = form_error(&data, &ProcessingLimits::default());
        assert_eq!(error.code(), SafetyCode::Malformed, "{error}");
    }
}

#[test]
fn many_paints_of_a_large_form_spend_the_decoded_budget_and_refuse() {
    let large = form_object("", &vec![b' '; 1 << 20]);
    let data = form_pdf("", "/Fm1 6 0 R", &b"/Fm1 Do ".repeat(10_000), &[large]);
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_all_stream_bytes = 8 << 20;
    let error = form_error(&data, &limits);
    assert_eq!(error.resource(), Some("total decoded stream bytes"));
}

#[test]
fn form_streams_count_toward_the_aggregate_content_ceiling() {
    let large = form_object("", &vec![b' '; 1 << 20]);
    let data = form_pdf("", "/Fm1 6 0 R", &b"/Fm1 Do ".repeat(4), &[large]);
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_interpreted_content_bytes = 3 << 20;
    let error = form_error(&data, &limits);
    assert_eq!(error.resource(), Some("interpreted content stream bytes"));
}

#[test]
fn a_wide_tree_of_forms_stops_at_the_content_token_limit() {
    let error = form_error(&nested_forms(4, 200), &ProcessingLimits::default());
    assert_eq!(error.resource(), Some("content tokens"));
}

#[test]
fn a_form_with_only_vector_graphics_adds_no_warning_and_no_refusal() {
    let document = form_document(&one_form_pdf(
        "BT /F1 12 Tf 72 740 Td (page text) Tj ET /Fm1 Do",
        "",
        "0 0 100 100 re S 1 0 0 rg 10 10 20 20 re f",
    ));
    assert!(
        document.diagnostics.is_empty(),
        "{:?}",
        document.diagnostics
    );
    let blank = form_document(&one_form_pdf("/Fm1 Do", "", "0 0 100 100 re S"));
    assert!(blank.diagnostics.is_empty(), "{:?}", blank.diagnostics);
}

#[test]
fn a_form_stream_filter_outside_the_allow_list_refuses_naming_the_filter() {
    let error = form_error(
        &one_form_pdf("/Fm1 Do", "/Filter /LZWDecode", "abc"),
        &ProcessingLimits::default(),
    );
    assert!(error.to_string().contains("LZWDecode"), "{error}");
}

#[test]
fn a_hex_encoded_form_stream_is_read() {
    let hex: String = FORM_TEXT
        .bytes()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let document = form_document(&one_form_pdf(
        "/Fm1 Do",
        "/Filter /ASCIIHexDecode",
        &format!("{hex}>"),
    ));
    assert!(format!("{document:?}").contains("text inside the form"));
}

#[test]
fn an_image_inside_a_form_that_cannot_be_embedded_is_reported_naming_the_form() {
    let form = form_object(
        "/Resources << /XObject << /Im1 7 0 R >> >>",
        b"q 50 0 0 50 10 10 cm /Im1 Do Q BT /F1 12 Tf 72 700 Td (kept) Tj ET",
    );
    let image = b"<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 8 /Length 1 >>\nstream\nx\nendstream".to_vec();
    let data = form_pdf("", "/Fm1 6 0 R", b"/Fm1 Do", &[form, image]);
    let document = form_document(&data);
    let messages: Vec<_> = document
        .diagnostics
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(messages[0].contains("Form XObject"), "{}", messages[0]);
}

#[test]
fn a_form_under_a_switched_off_layer_stays_hidden() {
    let data = form_pdf(
        LAYER_OFF,
        "/Fm1 7 0 R",
        b"BT /F1 12 Tf 72 740 Td (page text) Tj ET /Fm1 Do",
        &[
            OCG_6.as_bytes().to_vec(),
            form_object("/OC 6 0 R", FORM_TEXT.as_bytes()),
        ],
    );
    let document = form_document(&data);
    let text = format!("{document:?}");
    assert!(text.contains("page text") && !text.contains("text inside the form"));
    let constructs: Vec<_> = document
        .diagnostics
        .iter()
        .map(|d| d.construct.as_str())
        .collect();
    assert_eq!(constructs, ["optional content"]);
}

#[test]
fn a_form_whose_target_is_not_a_form_keeps_the_image_path() {
    let data = form_pdf(
        "",
        "/Im1 6 0 R",
        b"BT /F1 12 Tf 72 740 Td (page text) Tj ET /Im1 Do /Missing Do",
        &[b"<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 8 /Length 1 >>\nstream\nx\nendstream".to_vec()],
    );
    let document = form_document(&data);
    assert!(format!("{document:?}").contains("page text"));
}
