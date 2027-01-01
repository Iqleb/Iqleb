use super::support::*;
use super::*;

fn with_header(header: &str, bodies: &str, dictionary_tail: &str) -> Vec<u8> {
    let data = format!("{header}{bodies}");
    let dictionary = format!("/Type /ObjStm {dictionary_tail}");
    assemble(
        "Hello",
        &framed_object_stream(OBJECT_STREAM, &dictionary, data.as_bytes(), false),
        &xref_entries(&[]),
        false,
        "",
    )
}

#[test]
fn a_stream_object_inside_an_object_stream_is_refused() {
    let mut members = tree_members();
    members.push((8, "<< /Length 1 >>\nstream\nx\nendstream".to_owned()));
    refused_with(
        &compressed_with(&members, &tree_compressed()),
        "holds a stream object, which the PDF specification does not allow",
    );
}

#[test]
fn a_missing_or_wrong_n_or_first_is_refused() {
    let header = "1 0 ";
    let body = "<< /A 1 >>";
    for (tail, sentence) in [
        ("/First 4", "missing or wrong /N entry"),
        ("/N 1", "missing or wrong /First entry"),
        ("/N -1 /First 4", "missing or wrong /N entry"),
        ("/N 1 /First (4)", "missing or wrong /First entry"),
        ("/N 3 /First 4", "which its /First of 4 bytes cannot hold"),
        ("/N 2 /First 6", "which its /First of 6 bytes cannot hold"),
        (
            "/N 1000000 /First 10",
            "which its /First of 10 bytes cannot hold",
        ),
        ("/N 1 /First 4000", "/First beyond its decoded data"),
    ] {
        refused_with(&with_header(header, body, tail), sentence);
    }
    refused_with(
        &with_header("1 0 ", "<< /A 1 >>", "/N 2 /First 7"),
        "fewer than its /N of 2",
    );
    refused_with(
        &with_header("1 0 2 5 ", "<< /A 1 >>", "/N 1 /First 8"),
        "more than its /N of 1",
    );
    refused_with(
        &with_header("1 0 2 5 ", "<< /A 1 >><< >>", "/N 2 /First 8"),
        "inside another object",
    );
    refused_with(
        &with_header("1 0 ", "<< /A 1 >>", "/N 2 /First 8"),
        "fewer than its /N of 2",
    );
    refused_with(
        &with_header("1 0 2 x ", "<< /A 1 >>", "/N 2 /First 8"),
        "fewer than its /N of 2",
    );
}

#[test]
fn header_offsets_out_of_order_or_beyond_the_stream_are_refused() {
    for header in ["1 6 2 0 ", "1 0 2 0 ", "1 0 2 99 ", "1 99 "] {
        let count = header.split_whitespace().count() / 2;
        refused_with(
            &with_header(
                header,
                "<< /A 1 >>",
                &format!("/N {count} /First {}", header.len()),
            ),
            "out of order or beyond its data",
        );
    }
}

#[test]
fn an_offset_pointing_inside_another_object_is_refused() {
    let first = "<< /A (xyz) /B 2 >>";
    refused_with(
        &with_header("1 0 2 6 ", &format!("{first}\n<< /C 3 >>"), "/N 2 /First 8"),
        "points inside another object",
    );
    refused_with(
        &with_header("1 0 2 8 ", &format!("{first}\n<< /C 3 >>"), "/N 2 /First 8"),
        "points inside another object",
    );
}

#[test]
fn bytes_before_the_first_object_are_refused() {
    refused_with(
        &with_header("1 4 ", "junk<< /A 1 >>", "/N 1 /First 4"),
        "bytes before its first object",
    );
}

#[test]
fn duplicate_object_numbers_inside_one_object_stream_are_refused() {
    let mut members = tree_members();
    members.push((5, "<< /Type /Font >>".to_owned()));
    refused_with(
        &compressed_with(&members, &tree_compressed()),
        "holds object 5 twice",
    );
}

#[test]
fn a_type_two_entry_naming_a_stream_that_is_not_an_object_stream_is_refused() {
    for stream in [4, 99, 7] {
        let compressed = vec![(1, stream, 0), (2, OBJECT_STREAM, 1)];
        refused_with(
            &compressed_with(&tree_members(), &compressed),
            "which is not an object stream",
        );
    }
}

#[test]
fn a_type_two_entry_whose_index_does_not_hold_the_object_is_refused() {
    for (number, index) in [(1, 1), (2, 0), (3, 4), (5, 65535)] {
        let compressed = vec![(number, OBJECT_STREAM, index)];
        refused_with(
            &compressed_with(&tree_members(), &compressed),
            "which does not hold that object",
        );
    }
}

#[test]
fn an_extends_chain_is_refused_and_a_cycle_is_named() {
    let members = tree_members();
    let (first, data) = pack(&members);
    let base = format!("/Type /ObjStm /N {} /First {first}", members.len());
    let build = |extends: &str| {
        let second = framed_object_stream(
            8,
            &format!("/Type /ObjStm /N 1 /First 4 {extends}"),
            b"9 0 42",
            false,
        );
        let mut objects = framed_object_stream(
            OBJECT_STREAM,
            &format!("{base} /Extends 8 0 R"),
            &data,
            false,
        );
        objects.extend_from_slice(&second);
        assemble(
            "Hello",
            &objects,
            &xref_entries(&tree_compressed()),
            false,
            "",
        )
    };
    refused_as(
        &build(""),
        SafetyCode::UnsupportedFeature,
        "uses /Extends, which is outside",
    );
    refused_with(
        &build("/Extends 6 0 R"),
        "/Extends chain that forms a cycle",
    );
    refused_with(
        &build("/Extends 8 0 R"),
        "/Extends chain that forms a cycle",
    );
    let alone = framed_object_stream(
        OBJECT_STREAM,
        &format!("{base} /Extends 99 0 R"),
        &data,
        false,
    );
    refused_as(
        &assemble(
            "Hello",
            &alone,
            &xref_entries(&tree_compressed()),
            false,
            "",
        ),
        SafetyCode::UnsupportedFeature,
        "uses /Extends",
    );
}

#[test]
fn an_object_stream_with_a_generation_other_than_zero_is_refused() {
    let mut data = compressed_pdf("Hello", false);
    let at = find_subslice(&data, b"6 0 obj").unwrap();
    data[at + 2] = b'1';
    refused_with(&data, "generation other than 0");
}

#[test]
fn an_action_inside_an_object_stream_is_refused_like_a_top_level_action() {
    let mut members = tree_members();
    members.push((8, "<< /S /Launch /F (calc.exe) >>".to_owned()));
    let error = refused(&compressed_with(&members, &tree_compressed()));
    assert_ne!(error.code(), SafetyCode::Malformed, "{}", error.detail());
    assert!(error.detail().contains("action"), "{}", error.detail());
}

#[test]
fn a_cross_reference_stream_with_a_bad_dictionary_is_refused_next_to_an_object_stream() {
    let stream = object_stream(OBJECT_STREAM, &tree_members(), false);
    for (entries, extra, sentence) in [
        (xref_entries(&[]), "/W [1 2]", "missing or invalid /W"),
        (xref_entries(&[]), "/W [1 9 2]", "missing or invalid /W"),
        (xref_entries(&[]), "/Index [0]", "invalid /Index"),
        (
            xref_entries(&[]),
            "/Index [0 20]",
            "shorter than its /W and /Index",
        ),
    ] {
        let mut data = assemble("Hello", &stream, &entries, false, "");
        let xref = find_subslice(&data, b"/Type /XRef").unwrap();
        let end = xref + b"/Type /XRef".len();
        data.splice(end..end, format!(" {extra}").bytes());
        let error = refused(&data);
        assert!(
            error.detail().contains(sentence),
            "{extra}: {}",
            error.detail()
        );
    }
}

#[test]
fn decode_parameters_kept_in_an_object_stream_are_refused_instead_of_dropped() {
    let members = tree_members();
    let (first, data) = pack(&members);
    let dictionary = format!(
        "/Type /ObjStm /N {} /First {first} /Filter /FlateDecode /DecodeParms 30 0 R",
        members.len()
    );
    let stream = framed_object_stream(OBJECT_STREAM, &dictionary, &data, false);
    refused_with(
        &assemble("Hello", &stream, &xref_entries(&[]), false, ""),
        "keeps its /DecodeParms in an object that is missing or inside an object stream",
    );
    refused_with(
        &assemble(
            "Hello",
            &object_stream(OBJECT_STREAM, &tree_members(), false),
            &xref_entries(&[]),
            false,
            "/Filter /FlateDecode /DecodeParms [30 0 R]",
        ),
        "keeps its /DecodeParms",
    );
}

#[test]
fn decode_parameters_kept_in_a_top_level_object_are_read() {
    let members = tree_members();
    let (first, data) = pack(&members);
    let dictionary = format!(
        "/Type /ObjStm /N {} /First {first} /DecodeParms 30 0 R",
        members.len()
    );
    let mut objects = framed_object_stream(OBJECT_STREAM, &dictionary, &data, true);
    objects.extend_from_slice(b"30 0 obj\n<< /Predictor 1 >>\nendobj\n");
    let file = assemble(
        "Hello",
        &objects,
        &xref_entries(&tree_compressed()),
        false,
        "",
    );
    document_text(&file, &ProcessingLimits::default()).expect("converts");
}

fn extends_cycle_of(length: u32) -> Vec<u8> {
    let members = tree_members();
    let (first, data) = pack(&members);
    let mut objects = framed_object_stream(
        OBJECT_STREAM,
        &format!(
            "/Type /ObjStm /N {} /First {first} /Extends 10 0 R",
            members.len()
        ),
        &data,
        false,
    );
    for index in 0..length - 1 {
        let next = if index + 2 == length {
            OBJECT_STREAM
        } else {
            11 + index
        };
        objects.extend_from_slice(&framed_object_stream(
            10 + index,
            &format!("/Type /ObjStm /N 1 /First 4 /Extends {next} 0 R"),
            b"9 0 42",
            false,
        ));
    }
    assemble("Hello", &objects, &xref_entries(&[]), false, "")
}

#[test]
fn a_cycle_of_eight_object_streams_is_named_and_a_cycle_of_nine_is_only_unsupported() {
    refused_with(&extends_cycle_of(8), "forms a cycle");
    refused_as(
        &extends_cycle_of(9),
        SafetyCode::UnsupportedFeature,
        "uses /Extends, which is outside",
    );
}

#[test]
fn an_object_stream_listing_its_own_object_number_is_refused() {
    let mut members = tree_members();
    members.push((OBJECT_STREAM, "<< >>".to_owned()));
    refused_with(
        &compressed_with(&members, &tree_compressed()),
        "lists its own object number",
    );
}
