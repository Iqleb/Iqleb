use super::support::*;
use super::*;

#[test]
fn an_encrypted_cross_reference_stream_is_refused_before_any_object_stream_is_inflated() {
    let data = assemble(
        "Hello",
        &object_stream(OBJECT_STREAM, &tree_members(), true),
        &xref_entries(&tree_compressed()),
        false,
        "/Encrypt 9 0 R",
    );
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_all_stream_bytes = 1;
    let error = parse_pdf(&data, &limits, &WorkControl::default()).unwrap_err();
    assert_eq!(error.code(), SafetyCode::Encrypted, "{}", error.detail());
}

#[test]
fn an_encrypted_cross_reference_stream_wins_over_a_damaged_object_stream() {
    let damaged = framed_object_stream(
        OBJECT_STREAM,
        "/Type /ObjStm /N 5 /First 4",
        b"1 0 << >>",
        true,
    );
    let data = assemble(
        "Hello",
        &damaged,
        &xref_entries(&[]),
        false,
        "/Encrypt 9 0 R",
    );
    assert_eq!(refused(&data).code(), SafetyCode::Encrypted);
}

fn leading(white_space: &str) -> Vec<u8> {
    let members = tree_members();
    let mut header = String::new();
    let mut offset = white_space.len();
    for (number, body) in &members {
        header.push_str(&format!("{number} {offset} "));
        offset += body.len() + 1;
    }
    let bodies: String = members
        .iter()
        .map(|(_, body)| format!("{body}\n"))
        .collect();
    let data = format!("{header}{white_space}{bodies}");
    let dictionary = format!("/Type /ObjStm /N {} /First {}", members.len(), header.len());
    assemble(
        "Hello",
        &framed_object_stream(OBJECT_STREAM, &dictionary, data.as_bytes(), false),
        &xref_entries(&[]),
        false,
        "",
    )
}

#[test]
fn the_first_object_may_start_at_offset_zero_or_after_any_white_space() {
    for white_space in ["", " ", "\n\n", " \r\n\t "] {
        document_text(&leading(white_space), &ProcessingLimits::default())
            .unwrap_or_else(|error| panic!("{white_space:?}: {error}"));
    }
}

#[test]
fn members_join_from_one_stream_from_disjoint_streams_and_beside_top_level_objects() {
    let limits = ProcessingLimits::default();
    let one = compressed_pdf("Hello", false);
    let tree = tree_members();
    let split = {
        let mut objects = object_stream(OBJECT_STREAM, &tree[..2], false);
        objects.extend_from_slice(&object_stream(9, &tree[2..], false));
        assemble(
            "Hello",
            &objects,
            &xref_entries(&[
                (1, OBJECT_STREAM, 0),
                (2, OBJECT_STREAM, 1),
                (3, 9, 0),
                (5, 9, 1),
            ]),
            false,
            "",
        )
    };
    let beside = {
        let mut data = b"%PDF-1.5\n".to_vec();
        data.extend_from_slice(&content_stream_object(4, "Hello"));
        data.extend_from_slice(
            b"5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n",
        );
        data.extend_from_slice(&object_stream(OBJECT_STREAM, &tree[..3], false));
        data
    };
    let expected = document_text(&plain_pdf("Hello"), &limits).unwrap();
    for data in [one, split, beside] {
        assert_eq!(document_text(&data, &limits).unwrap(), expected);
    }
}
