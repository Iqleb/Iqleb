use super::*;

fn endobj_objects(content: &str) -> Vec<Vec<u8>> {
    vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_vec(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
        stream_object(content).into_bytes(),
    ]
}

fn endobj_pdf(objects: &[Vec<u8>], missing: &[usize], separator: &[u8]) -> Vec<u8> {
    let mut data = b"%PDF-1.4\n".to_vec();
    for (index, object) in objects.iter().enumerate() {
        data.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        data.extend_from_slice(object);
        data.extend_from_slice(if missing.contains(&(index + 1)) {
            separator
        } else {
            b"\nendobj\n"
        });
    }
    data.extend_from_slice(b"xref\n0 1\n0000000000 65535 f \ntrailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n0\n%%EOF\n");
    data
}

const BROKEN_TEST: &str = "BT /F1 12 Tf 72 700 Td (broken test) Tj ET";

fn endobj_text(objects: &[Vec<u8>], missing: &[usize], separator: &[u8]) -> String {
    document_text(
        &endobj_pdf(objects, missing, separator),
        &ProcessingLimits::default(),
    )
    .unwrap_or_else(|error| panic!("{missing:?}: {error:?}"))
}

#[test]
fn an_object_without_endobj_ends_at_the_next_object_header() {
    for missing in [vec![1], vec![4], vec![5], vec![1, 2], vec![2, 4]] {
        let text = endobj_text(&endobj_objects(BROKEN_TEST), &missing, b"\n");
        assert!(text.contains("broken test"), "{missing:?}: {text}");
    }
}

#[test]
fn a_header_on_the_same_line_ends_an_object_without_endobj() {
    let text = endobj_text(&endobj_objects(BROKEN_TEST), &[1], b" ");
    assert!(text.contains("broken test"), "{text}");
}

#[test]
fn a_stream_object_without_endobj_ends_at_the_next_header() {
    let mut objects = endobj_objects(BROKEN_TEST);
    objects.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>".to_vec());
    let text = endobj_text(&objects, &[5], b"\n");
    assert!(text.contains("broken test"), "{text}");
}

#[test]
fn the_last_non_stream_object_without_endobj_is_still_refused() {
    let mut objects = endobj_objects(BROKEN_TEST);
    objects.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>".to_vec());
    let data = endobj_pdf(&objects, &[6], b"\n");
    let truncated = &data[..find_subslice(&data, b"xref").expect("xref")];
    let error = document_text(truncated, &ProcessingLimits::default()).unwrap_err();
    assert_eq!(error.code(), SafetyCode::Malformed);
    assert!(
        error.detail().contains("no endobj marker"),
        "{}",
        error.detail()
    );
}

#[test]
fn header_text_inside_strings_comments_and_streams_does_not_end_an_object() {
    for catalog in [
        &b"<< /Type /Catalog /Pages 2 0 R /Note (7 0 obj) >>"[..],
        b"<< /Type /Catalog /Pages 2 0 R /Note <372030206f626a> >>",
        b"<< /Type /Catalog /Pages 2 0 R % 7 0 obj\n >>",
        b"<< /Type /Catalog /Pages 2 0 R /X << /Y (8 0 obj) >> >>",
    ] {
        let mut objects = endobj_objects(BROKEN_TEST);
        objects[0] = catalog.to_vec();
        let text = endobj_text(&objects, &[], b"\n");
        assert!(text.contains("broken test"), "{catalog:?}: {text}");
    }
    let content = format!("{BROKEN_TEST}\n9 0 obj ");
    let text = endobj_text(&endobj_objects(&content), &[], b"\n");
    assert!(text.contains("broken test"), "{text}");
    let mut objects = endobj_objects(BROKEN_TEST);
    objects[4] =
        format!("<< /Length 3 >>\nstream\n{BROKEN_TEST}\n9 0 obj \nendstream").into_bytes();
    let text = endobj_text(&objects, &[], b"\n");
    assert!(text.contains("broken test"), "{text}");
}

#[test]
fn an_object_without_endobj_and_an_unterminated_dictionary_is_still_refused() {
    let mut objects = endobj_objects(BROKEN_TEST);
    objects[2] = b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 5 0 R".to_vec();
    let data = endobj_pdf(&objects, &[3], b"\n");
    let error = document_text(&data, &ProcessingLimits::default()).unwrap_err();
    assert!(
        error.detail().contains("a dictionary is not closed"),
        "{}",
        error.detail()
    );
}

#[test]
fn a_single_number_before_obj_does_not_end_an_object() {
    for catalog in [
        &b"<< /Type /Catalog /Pages 2 0 R /Foo (x) 7 obj >>"[..],
        b"<< /Type /Catalog /Pages 2 0 R /Foo /Bar 7 obj >>",
    ] {
        let mut objects = endobj_objects(BROKEN_TEST);
        objects[0] = catalog.to_vec();
        let text = endobj_text(&objects, &[], b"\n");
        assert!(text.contains("broken test"), "{catalog:?}: {text}");
    }
}

#[test]
fn a_stream_followed_by_a_non_header_before_obj_is_still_refused() {
    for tail in [&b"\nfoo bar obj\n"[..], b"\n/Name 5 obj\n"] {
        let data = endobj_pdf(&endobj_objects(BROKEN_TEST), &[5], tail);
        let error = document_text(&data, &ProcessingLimits::default()).unwrap_err();
        assert!(
            error.detail().contains("unexpected bytes after endstream"),
            "{tail:?}: {}",
            error.detail()
        );
    }
}
