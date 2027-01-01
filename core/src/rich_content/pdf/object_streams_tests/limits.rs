use super::support::*;
use super::*;

fn limited(configure: impl FnOnce(&mut ProcessingLimits)) -> ProcessingLimits {
    let mut limits = ProcessingLimits::default();
    configure(&mut limits);
    limits
}

#[test]
fn the_object_limit_counts_top_level_and_compressed_objects_at_and_above_the_limit() {
    let data = compressed_pdf("Hello", false);
    let total = 3 + tree_members().len() as u64;
    let at_limit = limited(|limits| limits.pdf.max_objects = total);
    document_text(&data, &at_limit).expect("at the limit");
    let above = limited(|limits| limits.pdf.max_objects = total - 1);
    let error = document_text(&data, &above).unwrap_err();
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    assert!(error.detail().contains("objects"), "{}", error.detail());
}

#[test]
fn the_inflated_size_of_an_object_stream_counts_against_the_total_budget() {
    let data = compressed_pdf("Hello", true);
    let content = "BT /F1 12 Tf 72 720 Td (Hello) Tj ET".len() as u64;
    let inflated = pack(&tree_members()).1.len() as u64;
    let xref = xref_entries(&[]).len() as u64 * 7;
    let total = content + inflated + xref;
    let at_limit = limited(|limits| limits.pdf.max_all_stream_bytes = total);
    document_text(&data, &at_limit).expect("at the limit");
    let above = limited(|limits| limits.pdf.max_all_stream_bytes = total - 1);
    let error = document_text(&data, &above).unwrap_err();
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
}

#[test]
fn one_object_stream_is_inflated_once_however_many_entries_point_into_it() {
    let (members, entries) = extra_members(10, 1_500);
    let data = assemble(
        "Hello",
        &object_stream(OBJECT_STREAM, &members, true),
        &entries,
        false,
        "",
    );
    let content = "BT /F1 12 Tf 72 720 Td (Hello) Tj ET".len() as u64;
    let inflated = pack(&members).1.len() as u64;
    let total = content + inflated + entries.len() as u64 * 7;
    let tight = limited(|limits| limits.pdf.max_all_stream_bytes = total);
    document_text(&data, &tight).expect("one inflation fits the budget exactly");
}

#[test]
fn more_compressed_entries_than_the_object_limit_are_refused_while_they_are_read() {
    let (members, entries) = extra_members(10, 20);
    let data = assemble(
        "Hello",
        &object_stream(OBJECT_STREAM, &members, false),
        &entries,
        false,
        "",
    );
    let at_limit = limited(|limits| limits.pdf.max_objects = 27);
    document_text(&data, &at_limit).expect("24 compressed objects and 3 top-level fit 27");
    let too_many = limited(|limits| limits.pdf.max_objects = 23);
    let error = document_text(&data, &too_many).unwrap_err();
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    assert!(error.detail().contains("objects"), "{}", error.detail());
}

#[test]
fn one_object_stream_is_capped_at_a_sixteenth_of_the_decoded_stream_limit() {
    let length = pack(&tree_members()).1.len() as u64;
    for flated in [false, true] {
        let data = compressed_pdf("Hello", flated);
        let at_limit = limited(|limits| limits.pdf.max_stream_bytes = length * 16);
        document_text(&data, &at_limit).expect("at the cap");
        let above = limited(|limits| limits.pdf.max_stream_bytes = (length - 1) * 16);
        let error = document_text(&data, &above).unwrap_err();
        assert_eq!(error.code(), SafetyCode::LimitExceeded, "flated {flated}");
        assert!(
            error.detail().contains("decoded stream bytes"),
            "{}",
            error.detail()
        );
    }
}

#[test]
fn an_object_stream_that_inflates_past_the_cap_is_refused_before_it_is_parsed() {
    let mut data = b"1 0 ".to_vec();
    data.resize(20 * 1024 * 1024, b' ');
    let stream = framed_object_stream(OBJECT_STREAM, "/Type /ObjStm /N 1 /First 4", &data, true);
    let error = refused(&assemble("Hello", &stream, &xref_entries(&[]), false, ""));
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    assert!(
        error.detail().contains("decoded stream bytes"),
        "{}",
        error.detail()
    );
}

#[test]
fn more_object_stream_members_than_the_object_limit_are_refused_as_their_header_is_read() {
    let members: Vec<(u32, String)> = (10..300_010u32)
        .map(|number| (number, "<< >>".to_owned()))
        .collect();
    let mut entries = xref_entries(&[]);
    entries.resize(300_010, [0, 0, 0]);
    for (index, (number, _)) in members.iter().enumerate() {
        entries[*number as usize] = [2, u64::from(OBJECT_STREAM), index as u64];
    }
    let data = assemble(
        "Hello",
        &object_stream(OBJECT_STREAM, &members, true),
        &entries,
        true,
        "",
    );
    let error = refused(&data);
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    assert!(error.detail().contains("objects"), "{}", error.detail());
}

fn member_of(length: usize) -> Vec<(u32, String)> {
    let mut body = String::from("<< >>");
    body.push_str(&" ".repeat(length - body.len() - 1));
    let mut members = tree_members();
    members.push((8, body));
    members
}

#[test]
fn one_member_may_fill_a_quarter_mebibyte_and_not_one_byte_more() {
    let at_limit = compressed_with(&member_of(256 * 1024), &tree_compressed());
    document_text(&at_limit, &ProcessingLimits::default()).expect("at the limit");
    let above = compressed_with(&member_of(256 * 1024 + 1), &tree_compressed());
    let error = refused(&above);
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    assert!(
        error
            .detail()
            .contains("object stream member bytes is 262145"),
        "{}",
        error.detail()
    );
    let below = compressed_with(&member_of(256 * 1024 - 1), &tree_compressed());
    document_text(&below, &ProcessingLimits::default()).expect("below the limit");
}

#[test]
fn members_are_charged_to_the_object_limit_while_the_header_is_read() {
    let members: Vec<(u32, String)> = (10..60u32)
        .map(|number| (number, "<< >>".to_owned()))
        .collect();
    let data = compressed_with(&members, &[]);
    let at_limit = limited(|limits| limits.pdf.max_objects = 3 + 50);
    let passed = document_text(&data, &at_limit).unwrap_err();
    assert_eq!(passed.code(), SafetyCode::Malformed, "{}", passed.detail());
    let tight = limited(|limits| limits.pdf.max_objects = 3 + 49);
    let error = document_text(&data, &tight).unwrap_err();
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    assert!(
        error.detail().contains("objects is 53"),
        "{}",
        error.detail()
    );
}

fn two_cross_reference_streams(entries_each: usize) -> Vec<u8> {
    let stream = object_stream(OBJECT_STREAM, &tree_members(), false);
    let mut index = vec![(0, 1)];
    let mut entries = vec![[0, 0, 255]];
    for _ in 0..entries_each {
        index.push((1, 1));
        entries.push([2, OBJECT_STREAM.into(), 0]);
    }
    let first = xref_stream_raw(XREF_STREAM, [1, 3, 2], &index, &entries, false);
    let second = xref_stream_raw(8, [1, 3, 2], &index, &entries, false);
    let mut both = first;
    both.extend_from_slice(&second);
    assemble_with_xref("Hello", &stream, &both)
}

#[test]
fn compressed_entries_are_counted_across_every_cross_reference_stream() {
    let limit = limited(|limits| limits.pdf.max_objects = 40);
    document_text(&two_cross_reference_streams(20), &limit).expect("40 entries and 8 objects");
    let error = document_text(&two_cross_reference_streams(21), &limit).unwrap_err();
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    assert!(
        error
            .detail()
            .contains("compressed cross-reference entries is 41"),
        "{}",
        error.detail()
    );
}

fn index_with_pairs(pairs: u64) -> Vec<u8> {
    let stream = object_stream(OBJECT_STREAM, &tree_members(), false);
    let index: Vec<(u64, u64)> = (1..=pairs).map(|number| (number, 1)).collect();
    let entries: Vec<[u64; 3]> = index.iter().map(|_| [1, 0, 0]).collect();
    let xref = xref_stream_raw(XREF_STREAM, [1, 3, 2], &index, &entries, false);
    assemble_with_xref("Hello", &stream, &xref)
}

#[test]
fn the_index_of_a_cross_reference_stream_may_hold_as_many_pairs_as_the_object_limit() {
    let limit = limited(|limits| limits.pdf.max_objects = 60);
    document_text(&index_with_pairs(60), &limit).expect("60 pairs at a limit of 60");
    let error = document_text(&index_with_pairs(61), &limit).unwrap_err();
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    assert!(
        error
            .detail()
            .contains("cross-reference index numbers is 121"),
        "{}",
        error.detail()
    );
}

#[test]
fn a_width_array_with_a_fourth_entry_is_refused_while_it_is_read() {
    let stream = object_stream(OBJECT_STREAM, &tree_members(), false);
    let mut data = assemble("Hello", &stream, &xref_entries(&[]), false, "");
    let at = find_subslice(&data, b"/W [1 3 3]").unwrap();
    data.splice(at..at + 10, b"/W [1 3 3 1]".iter().copied());
    let error = refused(&data);
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    assert!(
        error.detail().contains("cross-reference width fields is 4"),
        "{}",
        error.detail()
    );
}

fn nested_member(levels: usize) -> Vec<u8> {
    let members = vec![(8, format!("{}{}", "[".repeat(levels), "]".repeat(levels)))];
    let mut all = tree_members();
    all.extend(members);
    compressed_with(&all, &tree_compressed())
}

#[test]
fn a_member_may_nest_sixty_five_levels_and_not_one_more() {
    document_text(&nested_member(65), &ProcessingLimits::default()).expect("at the bound");
    let error = refused(&nested_member(66));
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    assert!(
        error.detail().contains("dictionary nesting is 65"),
        "{}",
        error.detail()
    );
    document_text(&nested_member(64), &ProcessingLimits::default()).expect("below the bound");
}
