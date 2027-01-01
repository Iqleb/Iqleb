use super::test_support::*;
use super::*;

const PROGRAM: &str = "BT /F1 12 Tf 72 720 Td (Filter test) Tj ET";
const TRUNCATED: &str = "Flate content stream ends inside its deflate data";

fn refusal_of(encoded: &[u8], filter: &str) -> String {
    document_text(&filtered_pdf(filter, encoded), &ProcessingLimits::default())
        .unwrap_err()
        .to_string()
}

fn two_page_pdf(
    second_resources: &str,
    second_dict: &str,
    second_stream: &[u8],
    extra: &[u8],
) -> Vec<u8> {
    let first = "BT /F1 12 Tf 72 720 Td (one) Tj ET";
    let mut data = b"%PDF-1.4\n".to_vec();
    data.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
    data.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>\nendobj\n");
    for (number, contents, resources) in [
        (3, 5, "/Resources << /Font << /F1 7 0 R >> >>"),
        (4, 6, second_resources),
    ] {
        data.extend_from_slice(format!("{number} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] {resources} /Contents {contents} 0 R >>\nendobj\n").as_bytes());
    }
    data.extend_from_slice(format!("5 0 obj\n{}\nendobj\n", stream_object(first)).as_bytes());
    data.extend_from_slice(
        format!(
            "6 0 obj\n<< /Length {} {second_dict} >>\nstream\n",
            second_stream.len()
        )
        .as_bytes(),
    );
    data.extend_from_slice(second_stream);
    data.extend_from_slice(b"\nendstream\nendobj\n");
    data.extend_from_slice(
        b"7 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n",
    );
    data.extend_from_slice(extra);
    data.extend_from_slice(b"xref\n0 1\n0000000000 65535 f \ntrailer\n<< /Size 9 /Root 1 0 R >>\nstartxref\n0\n%%EOF\n");
    data
}

#[test]
fn a_refused_flate_content_stream_names_its_object_and_page() {
    let valid = flate(PROGRAM.repeat(40).as_bytes());
    let cut = &valid[..valid.len() / 2];
    for filter in ["/FlateDecode", "[/FlateDecode]"] {
        let message = refusal_of(cut, filter);
        assert!(message.contains(TRUNCATED), "{message}");
        assert!(message.contains("4 0 obj, page 1"), "{filter}: {message}");
    }
}

#[test]
fn every_flate_refusal_names_its_object_and_page() {
    let valid = flate(PROGRAM.as_bytes());
    let mut invalid_block = valid[..2].to_vec();
    invalid_block.extend_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF]);
    let mut preset_dictionary = vec![0x78, 0xBB];
    preset_dictionary.extend_from_slice(&valid[2..]);
    let cases = [
        ("invalid block", invalid_block),
        ("bad header check", vec![0x78, 0x00, 0x01]),
        ("preset dictionary", preset_dictionary),
        ("one byte", vec![0x78]),
    ];
    for (name, encoded) in cases {
        let message = refusal_of(&encoded, "/FlateDecode");
        assert!(message.contains("4 0 obj, page 1"), "{name}: {message}");
    }
}

#[test]
fn a_refused_flate_stream_on_a_later_page_names_that_page() {
    let valid = flate(PROGRAM.repeat(40).as_bytes());
    let message = document_text(
        &two_page_pdf(
            "/Resources << /Font << /F1 7 0 R >> >>",
            "/Filter /FlateDecode",
            &valid[..valid.len() / 2],
            b"",
        ),
        &ProcessingLimits::default(),
    )
    .unwrap_err()
    .to_string();
    assert!(message.contains("6 0 obj, page 2"), "{message}");
}

#[test]
fn a_refused_flate_form_stream_names_its_object_and_the_page_that_reached_it() {
    let valid = flate(PROGRAM.repeat(40).as_bytes());
    let data = form_pdf(
        "",
        "/Fm1 6 0 R",
        b"/Fm1 Do",
        &[form_object(
            "/Filter /FlateDecode",
            &valid[..valid.len() / 2],
        )],
    );
    let message = document_text(&data, &ProcessingLimits::default())
        .unwrap_err()
        .to_string();
    assert!(message.contains(TRUNCATED), "{message}");
    assert!(message.contains("6 0 obj, page 1"), "{message}");
}

#[test]
fn a_refused_flate_form_stream_on_a_later_page_names_that_page() {
    let valid = flate(PROGRAM.repeat(40).as_bytes());
    let mut form = format!(
        "8 0 obj\n<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] /Filter /FlateDecode /Length {} >>\nstream\n",
        valid.len() / 2
    )
    .into_bytes();
    form.extend_from_slice(&valid[..valid.len() / 2]);
    form.extend_from_slice(b"\nendstream\nendobj\n");
    let message = document_text(
        &two_page_pdf(
            "/Resources << /Font << /F1 7 0 R >> /XObject << /Fm1 8 0 R >> >>",
            "",
            b"/Fm1 Do",
            &form,
        ),
        &ProcessingLimits::default(),
    )
    .unwrap_err()
    .to_string();
    assert!(message.contains("8 0 obj, page 2"), "{message}");
}
