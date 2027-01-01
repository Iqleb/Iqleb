use crate::edge_cases_bson::Records;

pub(super) const CBOR: Records = Records {
    name: "case.cbor",
    whole: b"\xa1\x61a\x61x",
};

#[test]
fn lengths_far_beyond_the_file_are_refused() {
    for major in [0x5Bu8, 0x7B, 0x9B, 0xBB] {
        let mut bytes = b"\xa1\x61a".to_vec();
        bytes.push(major);
        bytes.extend_from_slice(&u64::MAX.to_be_bytes());
        CBOR.refuses(&bytes);
    }
}

#[test]
fn deeply_nested_arrays_maps_and_tags_are_refused() {
    for nest in [&[0x81u8][..], &[0x9F], &[0xA1, 0x61, b'a'], &[0xC1]] {
        let mut bytes = b"\xa1\x61a".to_vec();
        bytes.extend(nest.repeat(100_000));
        CBOR.refuses(&bytes);
    }
}

#[test]
fn stray_breaks_reserved_codes_and_invalid_text_are_refused() {
    for value in [&b"\xff"[..], b"\x1c", b"\xfc", b"\x61\xff", b"\x7f\x01\xff"] {
        let mut bytes = b"\xa1\x61a".to_vec();
        bytes.extend_from_slice(value);
        CBOR.refuses(&bytes);
    }
    CBOR.refuses(b"plain words\n");
}

#[test]
fn duplicate_keys_endless_strings_and_non_finite_numbers_return_a_clean_result() {
    CBOR.settles(b"\xa2\x61a\x01\x61a\x02");
    CBOR.settles(b"\xa1\x61a\x7f\xff");
    CBOR.settles(b"\xa1\x61a\xf9\x7e\x00");
    CBOR.settles(b"\xa1\x61a\x3b\xff\xff\xff\xff\xff\xff\xff\xff");
}
