use super::present_counts::present_rows;

#[test]
fn a_literal_counts_only_the_leading_bits_of_its_last_byte() {
    assert_eq!(present_rows(&[0xfe, 0xff, 0x61], 10), Some(9));
}

#[test]
fn a_run_counts_only_the_leading_bits_of_its_last_needed_byte() {
    assert_eq!(present_rows(&[0x00, 0x81], 10), Some(3));
}

#[test]
fn a_run_longer_than_the_rows_stops_at_a_byte_boundary() {
    assert_eq!(present_rows(&[0x00, 0x81], 8), Some(2));
}

#[test]
fn a_run_counts_every_whole_byte_it_needs() {
    assert_eq!(present_rows(&[0x01, 0x0f], 30), Some(14));
}

#[test]
fn no_rows_need_no_bytes() {
    assert_eq!(present_rows(&[], 0), Some(0));
}

#[test]
fn a_literal_missing_its_last_byte_is_short() {
    assert_eq!(present_rows(&[0xfe, 0xff], 10), None);
}

#[test]
fn a_run_missing_its_byte_is_short() {
    assert_eq!(present_rows(&[0x00], 10), None);
}
