use iqleb_core::font::{read_font, write_font, FontFormat, FontLimits};

use super::support::*;

#[test]
fn a_table_count_beyond_the_directory_is_damage_or_a_refusal() {
    let mut bytes = fixture("latin.ttf");
    set_u16(&mut bytes, 4, 500);
    assert_ne!(outcome(&bytes), "accepted");
}

#[test]
fn a_table_inside_the_directory_is_outside_the_file() {
    let mut bytes = fixture("latin.ttf");
    set_u32(&mut bytes, 12 + 8, 0);
    damaged(&bytes, "outside the file");
}

#[test]
fn a_table_length_of_four_gibibytes_is_refused_by_name() {
    let mut bytes = fixture("latin.ttf");
    set_u32(&mut bytes, 12 + 12, u32::MAX);
    assert_eq!(outcome(&bytes), "font-table-bytes");
}

#[test]
fn a_table_whose_offset_and_length_wrap_around_is_damage() {
    let mut bytes = fixture("latin.ttf");
    set_u32(&mut bytes, 12 + 8, u32::MAX - 2);
    set_u32(&mut bytes, 12 + 12, 8);
    damaged(&bytes, "outside the file");
}

#[test]
fn two_tables_at_the_same_offset_are_damage() {
    let mut bytes = fixture("latin.ttf");
    let first = get_u32(&bytes, 12 + 8);
    set_u32(&mut bytes, 12 + 16 * 2 + 8, first);
    damaged(&bytes, "overlap");
}

#[test]
fn a_table_nested_inside_another_is_damage() {
    let mut bytes = fixture("latin.ttf");
    let outer_at = (0..bytes[5] as usize)
        .max_by_key(|entry| get_u32(&bytes, 12 + 16 * entry + 12))
        .unwrap();
    let outer = get_u32(&bytes, 12 + 16 * outer_at + 8);
    let inner_at = (outer_at + 1) % bytes[5] as usize;
    set_u32(&mut bytes, 12 + 16 * inner_at + 8, outer + 4);
    damaged(&bytes, "overlap");
}

#[test]
fn lying_search_fields_are_regenerated_not_trusted() {
    let clean = fixture("latin.ttf");
    let mut lying = clean.clone();
    set_u16(&mut lying, 6, 0xFFFF);
    set_u16(&mut lying, 8, 0xFFFF);
    set_u16(&mut lying, 10, 0xFFFF);
    let (_, font) = read_font(&lying, &FontLimits::default()).unwrap();
    let (_, original) = read_font(&clean, &FontLimits::default()).unwrap();
    assert_eq!(
        write_font(&font, FontFormat::Ttf).unwrap(),
        write_font(&original, FontFormat::Ttf).unwrap()
    );
}

#[test]
fn lying_checksums_are_recomputed_not_trusted() {
    let clean = fixture("latin.ttf");
    let mut lying = clean.clone();
    for entry in 0..lying[5] as usize {
        set_u32(&mut lying, 12 + 16 * entry + 4, 0xDEAD_BEEF);
    }
    let (_, font) = read_font(&lying, &FontLimits::default()).unwrap();
    let (_, original) = read_font(&clean, &FontLimits::default()).unwrap();
    assert_eq!(
        write_font(&font, FontFormat::Ttf).unwrap(),
        write_font(&original, FontFormat::Ttf).unwrap()
    );
}

#[test]
fn a_table_starting_in_the_last_directory_entry_is_outside_the_file() {
    let bytes = plain_sfnt(&[(*b"abcd", 27, 10)]);
    damaged(&bytes, "outside the file");
    let clear = plain_sfnt(&[(*b"abcd", 28, 10)]);
    assert_eq!(outcome(&clear), "accepted");
}

#[test]
fn an_empty_table_is_read_wherever_it_points_up_to_the_end_of_the_file() {
    for offset in [0, 20, 28, 92] {
        let bytes = plain_sfnt(&[(*b"abcd", offset, 0)]);
        let (_, font) = read_font(&bytes, &FontLimits::default()).unwrap();
        assert_eq!(font.table(b"abcd"), Some(&[][..]));
    }
    damaged(&plain_sfnt(&[(*b"abcd", 93, 0)]), "outside the file");
}

#[test]
fn an_empty_table_inside_another_table_is_not_an_overlap() {
    let bytes = plain_sfnt(&[(*b"abcd", 44, 10), (*b"efgh", 48, 0)]);
    assert_eq!(outcome(&bytes), "accepted");
}

#[test]
fn the_sum_of_the_table_lengths_is_held_to_the_total_limit() {
    let bytes = plain_sfnt(&[(*b"abcd", 28, 10)]);
    let limits = FontLimits { total_bytes: 9 };
    assert!(matches!(
        read_font(&bytes, &limits),
        Err(iqleb_core::font::FontError::Refused(refusal)) if refusal.code == "font-total-bytes"
    ));
    let limits = FontLimits { total_bytes: 10 };
    assert!(read_font(&bytes, &limits).is_ok());
}
