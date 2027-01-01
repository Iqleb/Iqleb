use super::super::levels::{body_agrees, v2_levels_agree, ColumnShape};
use super::super::page_header::PageHeaderLite;
use super::support::{self, page, uleb};
use parquet::basic::{PageType, Type as PhysicalType};

const RLE_DICTIONARY: i32 = 8;
const WIDE_MAX_LEVEL: i16 = 255;

fn shape(max_definition: i16, dictionary_entries: Option<u32>) -> ColumnShape {
    ColumnShape {
        dictionary_entries,
        ..support::shape(PhysicalType::INT32, max_definition, 0)
    }
}

fn header(values: i32, definition_bytes: i32) -> PageHeaderLite {
    PageHeaderLite {
        v2_level_lengths: Some([definition_bytes, 0]),
        ..page(PageType::DATA_PAGE_V2, values, RLE_DICTIONARY, 0)
    }
}

fn levels_agree(stream: &[u8], values: i32, max_level: i16) -> bool {
    v2_levels_agree(
        stream,
        &header(values, stream.len() as i32),
        &shape(max_level, None),
    )
}

fn bit_packed(groups: u8, payload: &[u8]) -> Vec<u8> {
    [&[groups << 1 | 1][..], payload].concat()
}

fn indices_agree(width: u8, stream: &[u8], values: i32, entries: Option<u32>) -> bool {
    let page = [&[width][..], stream].concat();
    let mut page_header = header(values, 0);
    page_header.v2_level_lengths = None;
    body_agrees(&page, &page_header, &shape(0, entries))
}

#[test]
fn a_final_bit_packed_group_may_stop_at_the_last_value_it_needs() {
    for values in 1..=8usize {
        for present in 0..=8usize {
            let stream = bit_packed(1, &vec![0; present]);
            assert_eq!(
                levels_agree(&stream, values as i32, WIDE_MAX_LEVEL),
                present >= values,
                "{values} values, {present} bytes"
            );
        }
    }
}

#[test]
fn a_two_bit_group_of_four_values_fits_in_one_byte() {
    assert!(levels_agree(&[0x03, 0xff], 4, 3));
    assert!(levels_agree(&[0x03, 0xff, 0xff], 4, 3));
    assert!(!levels_agree(&[0x03], 4, 3));
    assert!(!levels_agree(&[0x03, 0xff], 5, 3));
    assert!(levels_agree(&[0x03, 0xff, 0x03], 5, 3));
}

#[test]
fn only_the_final_run_may_be_cut_short() {
    let first = bit_packed(1, &[0; 8]);
    for present in 0..=8usize {
        let stream = [first.clone(), bit_packed(1, &vec![0; present])].concat();
        assert_eq!(
            levels_agree(&stream, 9, WIDE_MAX_LEVEL),
            present >= 1,
            "{present} bytes"
        );
    }
    let cut_first = [bit_packed(1, &[0; 7]), bit_packed(1, &[0; 8])].concat();
    assert!(!levels_agree(&cut_first, 9, WIDE_MAX_LEVEL));
    assert!(!levels_agree(&bit_packed(2, &[0; 15]), 16, WIDE_MAX_LEVEL));
    assert!(levels_agree(&bit_packed(2, &[0; 9]), 9, WIDE_MAX_LEVEL));
    assert!(!levels_agree(&bit_packed(2, &[0; 8]), 9, WIDE_MAX_LEVEL));
}

#[test]
fn a_cut_level_stream_is_still_refused() {
    assert!(levels_agree(&[], 0, 3));
    assert!(!levels_agree(&[], 1, 3));
    assert!(!levels_agree(&bit_packed(1, &[]), 1, 3));
    assert!(!levels_agree(&[0x03, 0xff, 0x00, 0x00], 4, 3));
    assert!(!levels_agree(&[0x03, 0xff], 4, 2));
}

#[test]
fn padding_after_the_last_index_of_a_dictionary_page_is_ignored() {
    let group = bit_packed(1, &[0, 1, 0, 0, 0, 0, 0, 0]);
    for padding in 0..=9usize {
        let stream = [group.clone(), vec![0; padding]].concat();
        assert!(indices_agree(8, &stream, 3, Some(2)), "{padding} bytes");
    }
    let run = [0x06, 0x01];
    for padding in 0..=3usize {
        let stream = [&run[..], &vec![0; padding]].concat();
        assert!(indices_agree(8, &stream, 3, Some(2)), "{padding} bytes");
    }
}

#[test]
fn a_dictionary_index_page_is_still_refused_when_cut_or_out_of_range() {
    let group = bit_packed(1, &[0, 1, 2, 0, 0, 0, 0, 0]);
    assert!(indices_agree(8, &group, 3, Some(3)));
    assert!(!indices_agree(8, &group, 3, Some(2)));
    let padded = [group.clone(), vec![0; 3]].concat();
    assert!(!indices_agree(8, &padded, 3, Some(2)));
    assert!(!indices_agree(8, &bit_packed(1, &[0, 1]), 3, Some(3)));
    assert!(!indices_agree(8, &[0x06], 3, Some(3)));
    assert!(!indices_agree(8, &[0x04, 0x01], 3, Some(3)));
    assert!(!indices_agree(8, &[0x06, 0x05, 0x00], 3, Some(3)));
}

#[test]
fn a_zero_width_run_of_an_enormous_group_count_still_supplies_every_value() {
    let mut stream = Vec::new();
    uleb(1 << 62 | 1, &mut stream);
    assert!(indices_agree(0, &stream, 3, Some(1)));
}

#[test]
fn a_bit_packed_run_declaring_more_groups_than_its_values_need_is_refused() {
    assert!(!levels_agree(&[0x0b, 0xaa], 4, 2));
    assert!(!levels_agree(&[0x05, 0xaa], 4, 2));
    assert!(levels_agree(&[0x03, 0xaa], 4, 2));
    for width in 1..=15u32 {
        let max_level = ((1u32 << width) - 1) as i16;
        for values in 1..=70usize {
            let groups = values.div_ceil(8);
            let bytes = (values * width as usize).div_ceil(8);
            for extra in [0usize, 1, 3] {
                let stream = bit_packed(groups as u8 + extra as u8, &vec![0; bytes]);
                assert_eq!(
                    levels_agree(&stream, values as i32, max_level),
                    extra == 0,
                    "level width {width}, {values} values, {extra} extra groups"
                );
            }
        }
    }
    for width in 1..=32u8 {
        for values in 1..=70usize {
            let groups = values.div_ceil(8);
            let bytes = (values * usize::from(width)).div_ceil(8);
            for extra in [0usize, 1, 3] {
                let stream = bit_packed(groups as u8 + extra as u8, &vec![0; bytes]);
                assert_eq!(
                    indices_agree(width, &stream, values as i32, Some(1)),
                    extra == 0,
                    "index width {width}, {values} values, {extra} extra groups"
                );
            }
        }
    }
}

#[test]
fn only_zero_padding_may_follow_the_last_dictionary_index() {
    let group = bit_packed(1, &[0, 1, 0, 0, 0, 0, 0, 0]);
    for padding in [&[0xff][..], &[7, 7, 7], &[0, 0, 7], &[2, 1], &[0, 0, 0xff]] {
        let stream = [group.clone(), padding.to_vec()].concat();
        assert!(!indices_agree(8, &stream, 3, Some(2)), "{padding:?}");
    }
}

#[test]
fn a_zero_length_run_after_the_last_index_may_carry_any_value_byte() {
    let group = bit_packed(1, &[0, 1, 0, 0, 0, 0, 0, 0]);
    for padding in [&[0, 0x80][..], &[0, 0, 0, 0xff, 0]] {
        let stream = [group.clone(), padding.to_vec()].concat();
        assert!(indices_agree(8, &stream, 3, Some(2)), "{padding:?}");
    }
}

#[test]
fn a_bit_packed_run_of_no_groups_supplies_no_values_and_is_accepted() {
    assert!(levels_agree(&[0x03, 0xff, 0x01], 4, 3));
    assert!(levels_agree(&[0x01, 0x03, 0xff], 4, 3));
    let group = bit_packed(1, &[0, 1, 0, 0, 0, 0, 0, 0]);
    assert!(indices_agree(
        8,
        &[&[0x01][..], &group].concat(),
        3,
        Some(2)
    ));
}

#[test]
fn a_run_level_above_the_maximum_is_refused_in_a_version_1_page() {
    let mut page_header = header(1, 0);
    page_header.v2_level_lengths = None;
    page_header.encoding = Some(0);
    for level in [1u8, 3] {
        let page = [2, 0, 0, 0, 2, level, 7, 0, 0, 0];
        assert_eq!(
            body_agrees(&page, &page_header, &shape(1, None)),
            level == 1,
            "level {level}"
        );
    }
}

#[test]
fn a_lone_zero_byte_after_a_version_1_level_stream_is_refused() {
    let mut page_header = header(4, 0);
    page_header.v2_level_lengths = None;
    page_header.encoding = Some(0);
    let values = [0u8; 16];
    for (levels, accepted) in [
        (&[0x03, 0xff, 0x00][..], true),
        (&[0x03, 0xff, 0x00, 0x00], false),
    ] {
        let page = [&[levels.len() as u8, 0, 0, 0][..], levels, &values].concat();
        assert_eq!(
            body_agrees(&page, &page_header, &shape(3, None)),
            accepted,
            "{levels:?}"
        );
    }
}

#[test]
fn a_wide_index_cut_after_a_zero_header_must_be_zero() {
    let group = bit_packed(1, &[0; 9]);
    for (padding, accepted) in [
        (&[0, 0][..], true),
        (&[0, 5], false),
        (&[0, 0, 5], true),
        (&[0], true),
    ] {
        let stream = [group.clone(), padding.to_vec()].concat();
        assert_eq!(
            indices_agree(9, &stream, 3, Some(1)),
            accepted,
            "{padding:?}"
        );
    }
}
