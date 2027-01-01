use super::super::levels::{body_agrees, ColumnShape};
use super::super::page_header::PageHeaderLite;
use super::support::{self, PLAIN};
use parquet::basic::{PageType, Type as PhysicalType};

fn shape() -> ColumnShape {
    ColumnShape {
        type_length: 0,
        ..support::shape(PhysicalType::DOUBLE, 1, 0)
    }
}

fn header(values: i32) -> PageHeaderLite {
    support::page(PageType::DATA_PAGE, values, PLAIN, 0)
}

fn page(levels: &[u8], present: usize) -> Vec<u8> {
    [
        &(levels.len() as u32).to_le_bytes()[..],
        levels,
        &vec![0; present * 8],
    ]
    .concat()
}

fn counted_levels() -> Vec<u8> {
    vec![0x10, 0x01, 0x03, 0x0f]
}

#[test]
fn a_bit_packed_run_after_the_last_value_is_accepted() {
    let levels = [counted_levels(), vec![0x03, 0xff]].concat();
    assert!(body_agrees(&page(&levels, 12), &header(16), &shape()));
}

#[test]
fn a_wide_bit_packed_run_after_the_last_value_is_accepted() {
    let levels = [counted_levels(), vec![0x09], vec![0xff; 4]].concat();
    assert!(body_agrees(&page(&levels, 12), &header(16), &shape()));
}

#[test]
fn a_trailing_bit_packed_run_cut_short_is_refused() {
    let levels = [counted_levels(), vec![0x09], vec![0xff; 3]].concat();
    assert!(!body_agrees(&page(&levels, 12), &header(16), &shape()));
}

#[test]
fn a_trailing_run_followed_by_more_runs_is_refused() {
    let levels = [counted_levels(), vec![0x03, 0xff], vec![0x02, 0x01]].concat();
    assert!(!body_agrees(&page(&levels, 12), &header(16), &shape()));
}

#[test]
fn a_trailing_repeated_run_is_refused() {
    let levels = [counted_levels(), vec![0x08, 0x01]].concat();
    assert!(!body_agrees(&page(&levels, 12), &header(16), &shape()));
}

#[test]
fn levels_that_contradict_the_footer_are_refused() {
    assert!(!body_agrees(
        &page(&counted_levels(), 12),
        &header(17),
        &shape()
    ));
    assert!(!body_agrees(
        &page(&counted_levels(), 12),
        &header(11),
        &shape()
    ));
    assert!(!body_agrees(
        &page(&counted_levels(), 11),
        &header(16),
        &shape()
    ));
}

#[test]
fn a_bit_packed_run_after_the_last_dictionary_index_is_refused() {
    let mut dictionary = header(16);
    dictionary.encoding = Some(8);
    let mut dictionary_shape = shape();
    dictionary_shape.max_definition = 0;
    let page = [vec![1u8], vec![0x05, 0xff, 0xff], vec![0x03, 0xff]].concat();
    assert!(!body_agrees(&page, &dictionary, &dictionary_shape));
}
