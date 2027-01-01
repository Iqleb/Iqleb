use super::*;

fn tree_pdf(pages: &str, page_extra: &str, objects: &[&str]) -> Vec<u8> {
    let mut data = b"%PDF-1.4\n".to_vec();
    data.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
    data.extend_from_slice(format!("2 0 obj\n{pages}\nendobj\n").as_bytes());
    data.extend_from_slice(
        format!("3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R {page_extra} >>\nendobj\n").as_bytes(),
    );
    data.extend_from_slice(&content_object("x"));
    data.extend_from_slice(
        b"5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n",
    );
    for (index, object) in objects.iter().enumerate() {
        data.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", index + 6).as_bytes());
    }
    data.extend_from_slice(b"trailer\n<< /Size 20 /Root 1 0 R >>\n%%EOF\n");
    data
}

#[test]
fn indirect_kids_array_converts_like_the_direct_one() {
    let direct = converts(&tree_pdf(
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "",
        &[],
    ));
    let indirect = converts(&tree_pdf(
        "<< /Type /Pages /Kids 6 0 R /Count 1 >>",
        "",
        &["[3 0 R]"],
    ));
    assert_eq!(indirect, direct);
    let nested = converts(&tree_pdf(
        "<< /Type /Pages /Kids 6 0 R /Count 1 >>",
        "",
        &[
            "[7 0 R]",
            "<< /Type /Pages /Parent 2 0 R /Kids 8 0 R /Count 1 >>",
            "[3 0 R]",
        ],
    ));
    assert_eq!(nested, direct);
}

#[test]
fn indirect_kids_that_loop_or_are_not_arrays_are_refused() {
    let limits = ProcessingLimits::default();
    let control = WorkControl::default();
    for (pages, objects) in [
        ("<< /Type /Pages /Kids 2 0 R /Count 1 >>", vec![]),
        ("<< /Type /Pages /Kids 6 0 R /Count 1 >>", vec!["6 0 R"]),
        ("<< /Type /Pages /Kids 6 0 R /Count 1 >>", vec!["7"]),
        ("<< /Type /Pages /Kids 9 0 R /Count 1 >>", vec![]),
        ("<< /Type /Pages /Kids 4 0 R /Count 1 >>", vec![]),
        ("<< /Type /Pages /Kids 6 0 R /Count 1 >>", vec!["[2 0 R]"]),
    ] {
        let data = tree_pdf(pages, "", &objects);
        let error = parse_pdf(&data, &limits, &control).expect_err(pages);
        assert_eq!(error.code(), SafetyCode::Malformed, "{pages} {objects:?}");
    }
}

#[test]
fn indirect_annotation_flags_hide_the_annotation_like_direct_ones() {
    let plain = annotated_text("", &[]);
    for flags in ["/F 2", "/F 7 0 R", "/F 7 0 R /Ff 0"] {
        let field = widget(&format!("/V (hid) {flags}"));
        let text = annotated_text("/Annots [6 0 R]", &[&field, "2"]);
        assert_eq!(text, plain, "{flags}");
    }
    let visible = widget("/V (shown) /F 7 0 R");
    let text = annotated_text("/Annots [6 0 R]", &[&visible, "4"]);
    assert!(text.contains("shown"), "{text}");
    for object in ["/NotANumber", "6 0 R", "<< /A 1 >>"] {
        let text = annotated_text("/Annots [6 0 R]", &[&visible, object]);
        assert!(text.contains("shown"), "{object}");
    }
}
