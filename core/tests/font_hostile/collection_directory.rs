use iqleb_core::font::{read_collection, read_font, read_member, FontError, FontLimits, FontNote};

use super::support::*;

const MEMBERS_REFUSAL: &str = "font-collection-members";

fn directory_outcome(bytes: &[u8]) -> String {
    match read_collection(bytes, &FontLimits::default()) {
        Ok(collection) => format!("accepted {}", collection.len()),
        Err(FontError::Refused(refusal)) => refusal.code.to_owned(),
        Err(FontError::Damaged(reason)) => format!("damaged: {reason}"),
        Err(other) => panic!("{other}"),
    }
}

fn member_outcome(bytes: &[u8], index: usize) -> String {
    let collection = read_collection(bytes, &FontLimits::default()).unwrap();
    match read_member(bytes, &collection, index, &FontLimits::default()) {
        Ok(_) => "accepted".into(),
        Err(FontError::Refused(refusal)) => refusal.code.to_owned(),
        Err(FontError::Damaged(reason)) => format!("damaged: {reason}"),
        Err(other) => panic!("{other}"),
    }
}

fn two() -> Vec<u8> {
    collection(&[SINGLE, OTHER])
}

fn assert_damaged(found: &str, reason: &str) {
    assert!(
        found.starts_with("damaged") && found.contains(reason),
        "{found}"
    );
}

#[test]
fn a_well_formed_collection_lists_its_members_and_reads_each() {
    let bytes = two();
    assert_eq!(directory_outcome(&bytes), "accepted 2");
    assert_eq!(member_outcome(&bytes, 0), "accepted");
    assert_eq!(member_outcome(&bytes, 1), "accepted");
}

#[test]
fn a_member_count_above_the_limit_is_refused_by_name_before_any_allocation() {
    for count in [257, 65_536, u32::MAX] {
        let mut bytes = two();
        set_u32(&mut bytes, 8, count);
        assert_eq!(directory_outcome(&bytes), MEMBERS_REFUSAL, "{count}");
    }
}

#[test]
fn a_member_count_beyond_the_header_is_damage() {
    let mut bytes = two();
    set_u32(&mut bytes, 8, 200);
    assert_damaged(&directory_outcome(&bytes), "ends in the middle");
}

#[test]
fn a_collection_without_members_is_damage() {
    let mut bytes = two();
    set_u32(&mut bytes, 8, 0);
    assert_damaged(&directory_outcome(&bytes), "no fonts");
}

#[test]
fn an_unknown_collection_version_is_damage() {
    let mut bytes = two();
    set_u16(&mut bytes, 4, 3);
    assert_damaged(&directory_outcome(&bytes), "version");
}

#[test]
fn a_member_directory_beyond_the_file_is_damage() {
    for offset in [u32::MAX, u32::MAX - 4, 1 << 30] {
        let mut bytes = two();
        set_u32(&mut bytes, 12, offset);
        assert_damaged(&directory_outcome(&bytes), "outside the file");
    }
}

#[test]
fn a_member_directory_cut_by_the_end_of_the_file_is_damage() {
    let mut bytes = two();
    let at = bytes.len() as u32 - 8;
    set_u32(&mut bytes, 16, at);
    assert_damaged(&directory_outcome(&bytes), "outside the file");
}

#[test]
fn two_members_sharing_one_directory_are_damage() {
    let mut bytes = two();
    let first = get_u32(&bytes, 12);
    set_u32(&mut bytes, 16, first);
    assert_damaged(&directory_outcome(&bytes), "overlap");
}

#[test]
fn member_directories_that_overlap_are_damage() {
    let mut bytes = two();
    let first = get_u32(&bytes, 12);
    set_u32(&mut bytes, 16, first + 4);
    assert_damaged(&directory_outcome(&bytes), "overlap");
}

#[test]
fn a_member_directory_inside_the_header_is_damage() {
    let mut bytes = two();
    set_u32(&mut bytes, 12, 8);
    assert_damaged(&directory_outcome(&bytes), "overlap");
}

#[test]
fn a_member_table_count_above_the_limit_is_refused_by_name() {
    let mut bytes = two();
    let at = member_directory(&bytes, 0);
    set_u16(&mut bytes, at + 4, 513);
    assert_eq!(directory_outcome(&bytes), "font-table-count");
}

#[test]
fn members_declaring_more_output_than_the_ceiling_are_refused_by_name() {
    let table_len = 17 << 20;
    let members = 256;
    let directory_at = 12 + 4 * members;
    let dir_len = 12 + 16;
    let data_at = directory_at + members * dir_len;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"ttcf");
    bytes.extend_from_slice(&[0, 1, 0, 0]);
    bytes.extend_from_slice(&(members as u32).to_be_bytes());
    for index in 0..members {
        bytes.extend_from_slice(&((directory_at + index * dir_len) as u32).to_be_bytes());
    }
    for _ in 0..members {
        bytes.extend_from_slice(&0x0001_0000_u32.to_be_bytes());
        bytes.extend_from_slice(&1_u16.to_be_bytes());
        bytes.extend_from_slice(&[0; 6]);
        bytes.extend_from_slice(b"abcd");
        bytes.extend_from_slice(&[0; 4]);
        bytes.extend_from_slice(&(data_at as u32).to_be_bytes());
        bytes.extend_from_slice(&(table_len as u32).to_be_bytes());
    }
    bytes.resize(data_at + table_len, 0);
    assert_eq!(directory_outcome(&bytes), "font-collection-bytes");
}

#[test]
fn a_version_two_header_cut_inside_the_signature_fields_is_damage() {
    let mut bytes = two();
    set_u16(&mut bytes, 4, 2);
    bytes.truncate(12 + 8 + 4);
    assert_damaged(&directory_outcome(&bytes), "ends in the middle");
}

#[test]
fn a_version_two_signature_is_reported_and_not_carried() {
    let bytes = signed_collection(&[SINGLE, OTHER], 8);
    let collection = read_collection(&bytes, &FontLimits::default()).unwrap();
    for index in 0..2 {
        let font = read_member(&bytes, &collection, index, &FontLimits::default()).unwrap();
        assert_eq!(font.wrapper.lost, [FontNote::CollectionSignatureDropped]);
    }
    let unsigned = signed_collection(&[SINGLE], 0);
    let collection = read_collection(&unsigned, &FontLimits::default()).unwrap();
    let font = read_member(&unsigned, &collection, 0, &FontLimits::default()).unwrap();
    assert!(font.wrapper.lost.is_empty());
}

#[test]
fn a_member_whose_table_lies_outside_the_file_fails_alone() {
    let mut bytes = two();
    let at = member_directory(&bytes, 1);
    let beyond = bytes.len() as u32 - 2;
    set_u32(&mut bytes, at + 12 + 8, beyond);
    assert_eq!(member_outcome(&bytes, 0), "accepted");
    assert_damaged(&member_outcome(&bytes, 1), "outside the file");
}

#[test]
fn a_table_pointing_into_another_members_directory_is_outside_the_file() {
    let mut bytes = two();
    let other = member_directory(&bytes, 1);
    let at = member_directory(&bytes, 0);
    set_u32(&mut bytes, at + 12 + 8, other as u32);
    assert_damaged(&member_outcome(&bytes, 0), "outside the file");
}

#[test]
fn a_table_pointing_into_the_collection_header_is_outside_the_file() {
    let mut bytes = two();
    let at = member_directory(&bytes, 0);
    set_u32(&mut bytes, at + 12 + 8, 4);
    assert_damaged(&member_outcome(&bytes, 0), "outside the file");
}

#[test]
fn two_tables_of_one_member_that_overlap_are_damage() {
    let members: [TableData; 1] = [&[(*b"abcd", b"01234567"), (*b"efgh", b"89abcdef")]];
    let mut bytes = collection(&members);
    let at = member_directory(&bytes, 0);
    let first = get_u32(&bytes, at + 12 + 8);
    set_u32(&mut bytes, at + 12 + 16 + 8, first + 4);
    assert_damaged(&member_outcome(&bytes, 0), "overlap");
}

#[test]
fn shared_tables_between_members_are_not_overlap() {
    let mut bytes = two();
    let first = member_directory(&bytes, 0);
    let second = member_directory(&bytes, 1);
    let shared = get_u32(&bytes, first + 12 + 8);
    set_u32(&mut bytes, second + 12 + 8, shared);
    set_u32(&mut bytes, second + 12 + 12, 10);
    let collection = read_collection(&bytes, &FontLimits::default()).unwrap();
    let a = read_member(&bytes, &collection, 0, &FontLimits::default()).unwrap();
    let b = read_member(&bytes, &collection, 1, &FontLimits::default()).unwrap();
    assert_eq!(a.tables[0].data, b.tables[0].data);
}

#[test]
fn a_member_index_beyond_the_collection_is_damage_not_a_panic() {
    let bytes = two();
    assert_damaged(&member_outcome(&bytes, 2), "no member");
    assert_damaged(&member_outcome(&bytes, usize::MAX), "no member");
}

#[test]
fn read_font_still_refuses_a_collection_by_name() {
    let result = read_font(&two(), &FontLimits::default());
    assert!(matches!(
        result,
        Err(FontError::Refused(refusal)) if refusal.code == "font-collection"
    ));
}

#[test]
fn every_truncation_of_a_real_collection_reads_or_fails_without_panicking() {
    let bytes = fixture("cjk-pair.ttc");
    let limits = FontLimits::default();
    for length in 0..bytes.len() {
        let cut = &bytes[..length];
        let seen = read_collection(cut, &limits).map_or(true, |collection| {
            let refused = |index| read_member(cut, &collection, index, &limits).is_err();
            (0..collection.len())
                .filter(|index| refused(*index))
                .count()
                > 0
        });
        let only_padding_is_lost = bytes[length..].iter().all(|byte| *byte == 0);
        assert!(seen || only_padding_is_lost, "cut at {length}");
    }
}

#[test]
fn every_header_byte_of_a_real_collection_can_change_without_a_panic() {
    let bytes = fixture("cjk-pair.ttc");
    let limits = FontLimits::default();
    for at in 0..96 {
        for value in [0x00, 0x01, 0x7F, 0x80, 0xFF] {
            let mut changed = bytes.clone();
            changed[at] = value;
            if let Ok(collection) = read_collection(&changed, &limits) {
                for index in 0..collection.len() {
                    let _ = read_member(&changed, &collection, index, &limits);
                }
            }
        }
    }
}

#[test]
fn a_signature_slot_with_a_length_but_no_signature_tag_is_not_a_signature() {
    let mut bytes = signed_collection(&[SINGLE, OTHER], 8);
    bytes[20..24].copy_from_slice(&[0; 4]);
    let collection = read_collection(&bytes, &FontLimits::default()).unwrap();
    let font = read_member(&bytes, &collection, 0, &FontLimits::default()).unwrap();
    assert!(font.wrapper.lost.is_empty());
}

#[test]
fn a_member_with_exactly_the_table_limit_is_accepted() {
    let tags: Vec<[u8; 4]> = (0..512)
        .map(|index| format!("t{index:03}").into_bytes().try_into().unwrap())
        .collect();
    let tables: Vec<([u8; 4], &[u8])> = tags.iter().map(|tag| (*tag, &b"0123"[..])).collect();
    let bytes = collection(&[&tables]);
    assert_eq!(directory_outcome(&bytes), "accepted 1");
    assert_eq!(member_outcome(&bytes, 0), "accepted");
}

#[test]
fn a_directory_ending_at_the_end_of_the_file_is_read_to_its_tables() {
    let bytes = collection(&[&[]]);
    assert_damaged(&directory_outcome(&bytes), "no tables");
}

#[test]
fn declared_output_exactly_at_the_ceiling_is_accepted_and_one_byte_more_is_refused() {
    let mut bytes = collection(&[&[(*b"abcd", b"0123"), (*b"efgh", b"0123")]]);
    let at = member_directory(&bytes, 0) + 12;
    set_u32(&mut bytes, at + 12, 0x8000_0000);
    set_u32(&mut bytes, at + 16 + 12, 0x8000_0000);
    assert_eq!(directory_outcome(&bytes), "accepted 1");
    set_u32(&mut bytes, at + 16 + 12, 0x8000_0001);
    assert_eq!(directory_outcome(&bytes), "font-collection-bytes");
}

#[test]
fn an_overlap_names_the_two_structures_by_member_number() {
    let mut shared = two();
    let first = get_u32(&shared, 12);
    set_u32(&mut shared, 16, first);
    assert_damaged(
        &directory_outcome(&shared),
        "the directory of member 0 and the directory of member 1 overlap",
    );
    let mut inside_header = two();
    set_u32(&mut inside_header, 12, 8);
    assert_damaged(
        &directory_outcome(&inside_header),
        "the collection header and the directory of member 0 overlap",
    );
}

#[test]
fn an_overlap_names_the_directories_in_file_order_not_listing_order() {
    let mut bytes = two();
    let first = get_u32(&bytes, 12);
    set_u32(&mut bytes, 12, first + 4);
    set_u32(&mut bytes, 16, first);
    assert_damaged(
        &directory_outcome(&bytes),
        "the directory of member 1 and the directory of member 0 overlap",
    );
}

#[test]
fn a_one_byte_table_ending_where_another_directory_starts_is_not_inside_it() {
    let mut bytes = two();
    let second = member_directory(&bytes, 1);
    let copy = bytes[second..second + 28].to_vec();
    let moved = bytes.len();
    bytes.extend_from_slice(&copy);
    set_u32(&mut bytes, 16, moved as u32);
    let first = member_directory(&bytes, 0);
    set_u32(&mut bytes, first + 12 + 8, (moved - 1) as u32);
    set_u32(&mut bytes, first + 12 + 12, 1);
    assert_eq!(member_outcome(&bytes, 0), "accepted");
}
