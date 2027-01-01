use crate::edge_cases_bson::Records;

pub(super) const MSGPACK: Records = Records {
    name: "case.msgpack",
    whole: b"\x81\xa1a\xa1x",
};

#[test]
fn lengths_far_beyond_the_file_are_refused() {
    for header in [0xDBu8, 0xC6, 0xDD, 0xDF, 0xC9] {
        let mut bytes = b"\x81\xa1a".to_vec();
        bytes.push(header);
        bytes.extend_from_slice(&u32::MAX.to_be_bytes());
        MSGPACK.refuses(&bytes);
    }
    MSGPACK.refuses(&[0xDF, 0xFF, 0xFF, 0xFF, 0xFF]);
    MSGPACK.refuses(&[0xDD, 0xFF, 0xFF, 0xFF, 0xFF]);
}

#[test]
fn deeply_nested_values_are_refused() {
    for nest in [&[0x91u8][..], &[0x81, 0xA1, b'a']] {
        let mut bytes = b"\x81\xa1a".to_vec();
        bytes.extend(nest.repeat(100_000));
        bytes.push(0xC0);
        MSGPACK.refuses(&bytes);
    }
}

#[test]
fn invalid_text_reserved_bytes_and_wrong_roots_are_refused() {
    MSGPACK.refuses(b"\x81\xa1a\xa1\xff");
    MSGPACK.refuses(b"\x81\xa1\xff\xa1x");
    MSGPACK.refuses(b"\x81\xa1a\xc1");
    MSGPACK.refuses(b"plain words\n");
    MSGPACK.refuses(b"PK\x03\x04\x14\x00\x00\x00");
}

#[test]
fn duplicate_keys_and_non_finite_numbers_return_a_clean_result() {
    MSGPACK.settles(b"\x82\xa1a\x01\xa1a\x02");
    for value in [f64::NAN, f64::INFINITY] {
        let mut bytes = b"\x81\xa1a\xcb".to_vec();
        bytes.extend_from_slice(&value.to_be_bytes());
        MSGPACK.settles(&bytes);
    }
}
