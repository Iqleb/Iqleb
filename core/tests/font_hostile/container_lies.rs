use iqleb_core::font::{read_font, write_font, FontFormat, FontLimits};

use super::support::*;

fn woff_with_directory_lies(lie: impl Fn(&mut [u8], usize)) -> Vec<u8> {
    let mut bytes = fixture("latin.fonttools.woff");
    for entry in 0..bytes[13] as usize {
        lie(&mut bytes, 44 + 20 * entry);
    }
    bytes
}

#[test]
fn woff_checksum_lies_do_not_change_the_output() {
    let clean = fixture("latin.fonttools.woff");
    let lying = woff_with_directory_lies(|bytes, at| set_u32(bytes, at + 16, 0xDEAD_BEEF));
    let (_, font) = read_font(&lying, &FontLimits::default()).unwrap();
    let (_, original) = read_font(&clean, &FontLimits::default()).unwrap();
    assert_eq!(
        write_font(&font, FontFormat::Woff2).unwrap(),
        write_font(&original, FontFormat::Woff2).unwrap()
    );
}

#[test]
fn a_woff_table_whose_packed_length_exceeds_its_original_is_damage() {
    let mut bytes = fixture("latin.fonttools.woff");
    let original = get_u32(&bytes, 44 + 12);
    set_u32(&mut bytes, 44 + 8, original + 1);
    damaged(&bytes, "larger packed");
}

#[test]
fn a_woff_table_whose_data_starts_inside_the_header_is_damage() {
    let mut bytes = fixture("latin.fonttools.woff");
    set_u32(&mut bytes, 44 + 4, 0);
    damaged(&bytes, "outside the file");
}

#[test]
fn a_woff_table_with_no_data_but_a_declared_size_is_damage() {
    let mut bytes = fixture("latin.fonttools.woff");
    set_u32(&mut bytes, 44 + 4, 0);
    set_u32(&mut bytes, 44 + 8, 0);
    damaged(&bytes, "has no data");
}

#[test]
fn an_empty_woff_table_past_the_end_of_the_file_is_damage() {
    let mut bytes = fixture("latin.fonttools.woff");
    let end = bytes.len() as u32;
    set_u32(&mut bytes, 44 + 8, 0);
    set_u32(&mut bytes, 44 + 12, 0);
    set_u32(&mut bytes, 44 + 4, end + 1);
    damaged(&bytes, "offset but no length");
    set_u32(&mut bytes, 44 + 4, end);
    assert_eq!(outcome(&bytes), "accepted");
}

#[test]
fn woff_tables_at_the_same_offset_are_damage() {
    let mut bytes = fixture("latin.fonttools.woff");
    let first = get_u32(&bytes, 44 + 4);
    set_u32(&mut bytes, 44 + 20 + 4, first);
    damaged(&bytes, "overlap");
}

#[test]
fn a_woff_with_a_nonzero_reserved_field_is_damage() {
    let mut bytes = fixture("latin.fonttools.woff");
    set_u16(&mut bytes, 14, 1);
    damaged(&bytes, "reserved");
}

#[test]
fn woff2_with_a_total_beyond_the_limit_is_refused_before_the_stream_is_read() {
    let mut bytes = fixture("latin.fonttools.woff2");
    set_u32(&mut bytes, 16, u32::MAX);
    assert_eq!(outcome(&bytes), "font-total-bytes");
}

#[test]
fn woff2_with_a_header_length_that_lies_is_damage() {
    let mut bytes = fixture("latin.fonttools.woff2");
    let length = bytes.len() as u32;
    set_u32(&mut bytes, 8, length - 4);
    damaged(&bytes, "declares");
}

#[test]
fn woff2_with_a_compressed_length_of_four_gibibytes_is_damage() {
    let mut bytes = fixture("latin.fonttools.woff2");
    set_u32(&mut bytes, 20, u32::MAX);
    damaged(&bytes, "outside the file");
}

#[test]
fn woff2_with_a_nonzero_reserved_field_is_damage() {
    let mut bytes = fixture("latin.fonttools.woff2");
    set_u16(&mut bytes, 14, 1);
    damaged(&bytes, "reserved");
}

#[test]
fn woff2_with_a_base128_size_of_six_bytes_is_damage() {
    let mut bytes = fixture("latin.fonttools.woff2");
    bytes[48 + 1..48 + 7].copy_from_slice(&[0xFF; 6]);
    assert_ne!(outcome(&bytes), "accepted");
}

#[test]
fn woff2_that_repeats_a_table_is_damage() {
    let stream = vec![0_u8; 8];
    let table = |tag: &[u8; 4]| Woff2Table {
        flags: ARBITRARY,
        tag: *tag,
        original: 4,
        transformed: None,
    };
    let bytes = woff2(&[table(b"abcd"), table(b"abcd")], &stream, 8);
    assert_ne!(outcome(&bytes), "accepted");
}
