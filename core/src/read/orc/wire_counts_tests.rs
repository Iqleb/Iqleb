use super::wire_counts::{
    count_footer, count_metadata, FooterCounts, Refusal, MAX_ORC_LIST_ENTRIES,
};

const LIMIT: usize = MAX_ORC_LIST_ENTRIES as usize;

fn repeated(tag: u8, count: usize) -> Vec<u8> {
    [tag, 0].repeat(count)
}

fn entry(tag: u8, body: &[u8]) -> Vec<u8> {
    let mut bytes = vec![tag];
    let mut length = body.len();
    while length >= 0x80 {
        bytes.push((length & 0x7f) as u8 | 0x80);
        length >>= 7;
    }
    bytes.push(length as u8);
    bytes.extend_from_slice(body);
    bytes
}

fn footer_counts(types: u64, stripes: u64, statistics: u64) -> FooterCounts {
    FooterCounts {
        types,
        stripes,
        statistics,
    }
}

fn over(result: Result<FooterCounts, Refusal>, expected: &str) {
    match result {
        Err(Refusal::Over { what, count }) => {
            assert_eq!(what, expected);
            assert_eq!(count, MAX_ORC_LIST_ENTRIES + 1);
        }
        other => panic!(
            "expected the {expected} limit, got {:?}",
            other.err().is_some()
        ),
    }
}

fn damaged<T>(result: Result<T, Refusal>) {
    assert!(matches!(result, Err(Refusal::Damaged)));
}

#[test]
fn each_footer_list_is_accepted_at_the_limit_and_refused_one_over() {
    for (tag, what) in [
        (0x1a, "stripes"),
        (0x22, "types"),
        (0x2a, "user metadata items"),
    ] {
        assert!(count_footer(&repeated(tag, LIMIT)).is_ok(), "{what}");
        over(count_footer(&repeated(tag, LIMIT + 1)), what);
    }
}

#[test]
fn encryption_entries_are_accepted_at_the_limit_and_refused_one_over() {
    let body = |count: usize| entry(0x52, &repeated(0x1a, count));
    assert!(count_footer(&body(LIMIT)).is_ok());
    over(count_footer(&body(LIMIT + 1)), "encryption entries");
}

#[test]
fn field_names_and_attributes_are_accepted_at_the_limit_and_refused_one_over() {
    for (tag, what) in [(0x1a, "field names"), (0x3a, "type attributes")] {
        let wrap = |count: usize| entry(0x22, &repeated(tag, count));
        let accepted = wrap(LIMIT);
        assert!(count_footer(&accepted).is_ok(), "{what}");
        over(count_footer(&wrap(LIMIT + 1)), what);
    }
}

#[test]
fn footer_statistics_may_equal_the_type_count_but_not_exceed_it() {
    let types = [repeated(0x22, 3), repeated(0x3a, 3)].concat();
    assert!(count_footer(&types).is_ok());
    damaged(count_footer(
        &[repeated(0x22, 3), repeated(0x3a, 4)].concat(),
    ));
    damaged(count_footer(&repeated(0x3a, 1)));
}

#[test]
fn footer_statistics_over_the_limit_report_the_limit() {
    let types = repeated(0x22, LIMIT);
    let at = [types.clone(), repeated(0x3a, LIMIT)].concat();
    assert!(count_footer(&at).is_ok());
    over(
        count_footer(&[types, repeated(0x3a, LIMIT + 1)].concat()),
        "column statistics",
    );
}

#[test]
fn subtypes_may_fill_the_tree_but_not_exceed_it() {
    let two_children = entry(0x22, &[0x12, 0x02, 0x01, 0x02]);
    let leaf = repeated(0x22, 2);
    assert!(count_footer(&[two_children.clone(), leaf.clone()].concat()).is_ok());
    damaged(count_footer(&two_children));
    let unpacked = entry(0x22, &[0x10, 0x01, 0x10, 0x02]);
    assert!(count_footer(&[unpacked.clone(), leaf.clone()].concat()).is_ok());
    damaged(count_footer(&unpacked));
    let multibyte = entry(0x22, &[0x12, 0x03, 0x81, 0x01, 0x02]);
    assert!(count_footer(&[multibyte.clone(), repeated(0x22, 2)].concat()).is_ok());
    damaged(count_footer(&multibyte));
}

#[test]
fn metadata_stripe_statistics_may_equal_the_stripe_count_but_not_exceed_it() {
    let counts = footer_counts(2, 3, 0);
    assert!(count_metadata(&repeated(0x0a, 3), &counts).is_ok());
    damaged(count_metadata(&repeated(0x0a, 4), &counts));
}

#[test]
fn metadata_column_statistics_per_stripe_may_equal_the_type_count_but_not_exceed_it() {
    let counts = footer_counts(3, 2, 0);
    assert!(count_metadata(&entry(0x0a, &repeated(0x0a, 3)), &counts).is_ok());
    damaged(count_metadata(&entry(0x0a, &repeated(0x0a, 4)), &counts));
}

#[test]
fn metadata_column_statistics_share_the_limit_with_the_footer() {
    let wide = footer_counts(MAX_ORC_LIST_ENTRIES, 1, 1);
    let message = |count: usize| entry(0x0a, &repeated(0x0a, count));
    assert!(count_metadata(&message(LIMIT - 1), &wide).is_ok());
    assert!(matches!(
        count_metadata(&message(LIMIT), &wide),
        Err(Refusal::Over {
            what: "column statistics",
            ..
        })
    ));
}

#[test]
fn metadata_column_statistics_across_stripes_share_the_limit() {
    let counts = footer_counts(MAX_ORC_LIST_ENTRIES, MAX_ORC_LIST_ENTRIES, 0);
    let stripe = entry(0x0a, &repeated(0x0a, 32));
    let stripes = LIMIT / 32;
    assert!(count_metadata(&stripe.repeat(stripes), &counts).is_ok());
    assert!(matches!(
        count_metadata(&stripe.repeat(stripes + 1), &counts),
        Err(Refusal::Over { .. })
    ));
}

#[test]
fn unknown_fields_of_every_legal_wire_type_are_skipped() {
    let mut footer = vec![0x30, 0x05];
    footer.extend([0x41, 1, 2, 3, 4, 5, 6, 7, 8]);
    footer.extend([0x6a, 0x02, 0xff, 0xff]);
    footer.extend([0x75, 1, 2, 3, 4]);
    footer.extend([0x63, 0x08, 0x01, 0x64]);
    footer.extend(repeated(0x22, 2));
    footer.extend(repeated(0x3a, 2));
    let counts = count_footer(&footer).expect("legal unknown fields");
    assert_eq!((counts.types, counts.stripes, counts.statistics), (2, 0, 2));
}

#[test]
fn a_nested_group_is_skipped_to_its_matching_end() {
    let footer = [vec![0x63, 0x0b, 0x0c, 0x64], repeated(0x22, 1)].concat();
    assert_eq!(count_footer(&footer).expect("group").types, 1);
    damaged(count_footer(&[0x63, 0x0b, 0x0c]));
}

#[test]
fn malformed_wire_data_is_damaged() {
    damaged(count_footer(&[0x00, 0x01]));
    damaged(count_footer(&[0x37]));
    damaged(count_footer(&[0x3e]));
    damaged(count_footer(&[0x3a]));
    damaged(count_footer(&[0x3a, 0x05, 0x00]));
    damaged(count_footer(&[0x41, 1, 2, 3]));
    damaged(count_footer(&[0x45, 1, 2, 3]));
    damaged(count_footer(&[0x38]));
    damaged(count_footer(&[0x63, 0x08]));
    damaged(count_footer(&[
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
    ]));
    damaged(count_footer(&[0x80, 0x80, 0x80, 0x80, 0x20]));
    damaged(count_footer(&[
        0x3a, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
    ]));
    damaged(count_footer(&[0x38, 0x80]));
}

#[test]
fn a_repeated_message_field_with_a_scalar_wire_type_is_damaged() {
    for tag in [0x18, 0x20, 0x28, 0x38, 0x50] {
        damaged(count_footer(&[tag, 0x01]));
    }
    damaged(count_footer(&entry(0x22, &[0x18, 0x01])));
    damaged(count_footer(&entry(0x22, &[0x38, 0x01])));
    damaged(count_metadata(&[0x08, 0x01], &footer_counts(1, 1, 0)));
    damaged(count_metadata(
        &entry(0x0a, &[0x08, 0x01]),
        &footer_counts(1, 1, 0),
    ));
}

#[test]
fn a_group_skips_every_inner_wire_form_by_its_length() {
    let inner = [
        vec![0x09],
        vec![0x0c; 8],
        vec![0x12, 0x02, 0x0c, 0x0c],
        vec![0x1d],
        vec![0x0c; 4],
    ]
    .concat();
    let footer = [vec![0x63], inner, vec![0x64], repeated(0x22, 1)].concat();
    assert_eq!(count_footer(&footer).expect("group").types, 1);
}

#[test]
fn a_key_that_does_not_fit_32_bits_is_damaged_and_the_largest_one_that_does_is_not() {
    damaged(count_footer(&[0x80, 0x80, 0x80, 0x80, 0x10, 0x00]));
    assert!(count_footer(&[0xf8, 0xff, 0xff, 0xff, 0x0f, 0x00]).is_ok());
}

#[test]
fn subtype_references_equal_to_the_type_count_are_damaged() {
    let three_children = entry(0x22, &[0x12, 0x03, 0x01, 0x02, 0x03]);
    damaged(count_footer(
        &[three_children.clone(), repeated(0x22, 2)].concat(),
    ));
    assert!(count_footer(&[three_children, repeated(0x22, 3)].concat()).is_ok());
}

#[test]
fn a_lone_type_with_one_subtype_reference_is_damaged() {
    damaged(count_footer(&entry(0x22, &[0x10, 0x01])));
    assert!(count_footer(&entry(0x22, &[])).is_ok());
}

#[test]
fn a_length_that_needs_more_than_32_bits_is_damaged() {
    damaged(count_footer(&[0x3a, 0x80, 0x80, 0x80, 0x80, 0x10]));
    damaged(count_footer(&[
        0x3a, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x7f,
    ]));
}
