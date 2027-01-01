use super::stream_sets::present_has_values;

#[test]
fn a_run_of_zero_bytes_covering_every_row_holds_no_values() {
    assert_eq!(present_has_values(&[0x00, 0x00], 24), Some(false));
    assert_eq!(present_has_values(&[0x00, 0x00], 17), Some(false));
}

#[test]
fn a_set_bit_in_a_run_or_a_literal_is_a_value() {
    assert_eq!(present_has_values(&[0x00, 0x80], 24), Some(true));
    assert_eq!(
        present_has_values(&[0xfd, 0x00, 0x00, 0x01], 24),
        Some(true)
    );
    assert_eq!(
        present_has_values(&[0xfd, 0x00, 0x00, 0x00], 24),
        Some(false)
    );
}

#[test]
fn a_stream_that_does_not_cover_exactly_the_rows_is_not_a_presence_stream() {
    assert_eq!(present_has_values(&[0x00, 0x00], 25), None);
    assert_eq!(present_has_values(&[0x00, 0x00], 8), None);
    assert_eq!(present_has_values(&[0xfd, 0x00], 24), None);
    assert_eq!(present_has_values(&[], 8), None);
    assert_eq!(present_has_values(&[0x00], 24), None);
}
