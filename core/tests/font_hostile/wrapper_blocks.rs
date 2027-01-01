use super::support::*;

#[test]
fn woff_metadata_and_private_data_that_overlap_are_damage() {
    let mut bytes = fixture("metadata.woff");
    let (meta_at, meta_len) = (get_u32(&bytes, 24), get_u32(&bytes, 28));
    assert!(meta_len > 0 && get_u32(&bytes, 36) > 0);
    set_u32(&mut bytes, 36, meta_at);
    set_u32(&mut bytes, 40, meta_len);
    damaged(&bytes, "overlap");
}

#[test]
fn woff_metadata_that_overlaps_a_table_is_damage() {
    let mut bytes = fixture("metadata.woff");
    let table_at = get_u32(&bytes, 44 + 4);
    let meta_len = get_u32(&bytes, 28);
    set_u32(&mut bytes, 24, table_at);
    set_u32(&mut bytes, 28, meta_len);
    assert_ne!(outcome(&bytes), "accepted");
}

#[test]
fn woff_private_data_past_the_end_is_damage() {
    let mut bytes = fixture("metadata.woff");
    set_u32(&mut bytes, 40, u32::MAX);
    damaged(&bytes, "outside the file");
}

#[test]
fn woff_metadata_with_an_offset_and_no_length_is_damage() {
    let mut bytes = fixture("metadata.woff");
    set_u32(&mut bytes, 28, 0);
    damaged(&bytes, "offset but no length");
}

#[test]
fn woff2_metadata_and_private_data_that_overlap_are_damage() {
    let mut bytes = fixture("metadata.woff2");
    let (meta_at, meta_len) = (get_u32(&bytes, 28), get_u32(&bytes, 32));
    assert!(meta_len > 0 && get_u32(&bytes, 40) > 0);
    set_u32(&mut bytes, 40, meta_at);
    set_u32(&mut bytes, 44, meta_len);
    damaged(&bytes, "overlap");
}

#[test]
fn woff2_metadata_inside_the_compressed_table_data_is_damage() {
    let mut bytes = fixture("metadata.woff2");
    set_u32(&mut bytes, 28, 48);
    damaged(&bytes, "outside the file");
}

#[test]
fn woff2_private_data_past_the_end_is_damage() {
    let mut bytes = fixture("metadata.woff2");
    set_u32(&mut bytes, 44, u32::MAX);
    damaged(&bytes, "outside the file");
}

#[test]
fn woff2_metadata_that_declares_more_than_the_block_limit_is_refused() {
    let mut bytes = fixture("metadata.woff2");
    set_u32(&mut bytes, 36, 0x7000_0000);
    assert_eq!(outcome(&bytes), "font-block-bytes");
}

#[test]
fn woff_metadata_that_declares_more_than_the_block_limit_is_refused() {
    let mut bytes = fixture("metadata.woff");
    set_u32(&mut bytes, 32, 0x7000_0000);
    assert_eq!(outcome(&bytes), "font-block-bytes");
}
