use super::*;

fn xz_head(block: &[u8]) -> Vec<u8> {
    let mut head = XZ_MAGIC.to_vec();
    head.extend([0, 1, 0, 0, 0, 0]);
    head.extend(block);
    head
}

#[test]
fn the_xz_dictionary_is_the_lzma2_property_of_the_first_block() {
    let head = xz_head(&[2, 0, 0x21, 1, 30, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(xz_dictionary(&head), Some(128 * MIB));
    let head = xz_head(&[2, 0, 0x21, 1, 29, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(xz_dictionary(&head), Some(96 * MIB));
    let head = xz_head(&[2, 0, 0x21, 1, 40, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(xz_dictionary(&head), Some(u64::from(u32::MAX)));
}

#[test]
fn the_xz_dictionary_is_found_behind_sizes_and_other_filters() {
    let head = xz_head(&[4, 0xC1, 5, 7, 0x03, 1, 0, 0x21, 1, 24, 0, 0, 0, 0, 0, 0]);
    assert_eq!(xz_dictionary(&head), Some(16 * MIB));
}

#[test]
fn a_malformed_xz_header_has_no_dictionary() {
    assert_eq!(xz_dictionary(&[]), None);
    assert_eq!(xz_dictionary(&xz_head(&[0])), None);
    assert_eq!(xz_dictionary(&xz_head(&[2, 0, 0x21, 1, 41, 0, 0, 0])), None);
    assert_eq!(xz_dictionary(&xz_head(&[2, 0, 0x21, 9, 26, 0, 0, 0])), None);
    assert_eq!(
        xz_dictionary(&xz_head(&[2, 0xFF, 0x80, 0x80, 0x80, 0x80])),
        None
    );
    assert_eq!(xz_dictionary(&xz_head(&[200, 0, 0x21, 1])), None);
}

#[test]
fn the_lzma_dictionary_is_the_four_bytes_after_the_properties() {
    let mut head = vec![0x5D];
    head.extend((128 * MIB as u32).to_le_bytes());
    assert_eq!(lzma_dictionary(&head), Some(128 * MIB));
    head[0] = 225;
    assert_eq!(lzma_dictionary(&head), None);
    assert_eq!(lzma_dictionary(&head[..4]), None);
}

#[test]
fn the_zstd_window_comes_from_the_descriptor_or_the_content_size() {
    assert_eq!(
        zstd_window(&[0x28, 0xB5, 0x2F, 0xFD, 0, 0x88]),
        Some(128 * MIB)
    );
    assert_eq!(
        zstd_window(&[0x28, 0xB5, 0x2F, 0xFD, 0, 0x91]),
        Some(288 * MIB)
    );
    let mut single = vec![0x28, 0xB5, 0x2F, 0xFD, 0xE0];
    single.extend((300 * MIB).to_le_bytes());
    assert_eq!(zstd_window(&single), Some(300 * MIB));
    assert_eq!(
        zstd_window(&[0x28, 0xB5, 0x2F, 0xFD, 0x63, 7, 0, 0, 0]),
        None
    );
    assert_eq!(zstd_window(&[0x28, 0xB5, 0x2F, 0xFD, 0x00]), None);
    assert_eq!(zstd_window(&[1, 2, 3]), None);
}

#[test]
fn mutated_headers_never_panic() {
    let seeds: [&[u8]; 3] = [
        &[
            0xFD, b'7', b'z', b'X', b'Z', 0, 0, 1, 0, 0, 0, 0, 2, 0, 0x21, 1, 26, 0, 0, 0,
        ],
        &[0x5D, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0],
        &[0x28, 0xB5, 0x2F, 0xFD, 0xE0, 0, 0, 0, 0x12, 0, 0, 0, 0],
    ];
    let mut seed = crate::test_support::Xorshift(0x9E37_79B9_7F4A_7C15);
    for _ in 0..20_000 {
        let mut head = seeds[(seed.next() % 3) as usize].to_vec();
        for _ in 0..=seed.next() % 4 {
            let at = (seed.next() % head.len() as u64) as usize;
            head[at] = seed.next() as u8;
        }
        head.truncate((seed.next() % (head.len() as u64 + 1)) as usize);
        for codec in [Codec::Xz, Codec::Lzma, Codec::Zstd] {
            let _ = codec.declared_in(&head);
        }
    }
}
