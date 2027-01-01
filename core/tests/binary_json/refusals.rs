use super::support::{
    bson_doc, bson_string, cb_array, cb_head, cb_map, cb_text, mp_array, mp_map, mp_str, refusal,
    write,
};

fn assert_refused(name: &str, bytes: &[u8], expected: &str) {
    let dir = tempfile::tempdir().unwrap();
    let message = refusal(&write(dir.path(), name, bytes));
    assert!(
        message.contains(expected),
        "{name}: expected '{expected}' in: {message}"
    );
}

#[test]
fn messagepack_array_length_beyond_the_file_is_refused_before_allocation() {
    assert_refused(
        "huge.msgpack",
        &[0xdd, 0xff, 0xff, 0xff, 0xff, 0x80],
        "declares 4294967295 elements but the file is shorter",
    );
}

#[test]
fn messagepack_map_length_beyond_the_file_is_refused_before_allocation() {
    assert_refused(
        "map.msgpack",
        &[0x91, 0xdf, 0xff, 0xff, 0xff, 0xff],
        "declares 4294967295 entries but the file is shorter",
    );
}

#[test]
fn messagepack_string_length_beyond_the_file_is_refused() {
    let bytes = [
        vec![0x81, 0xa1, b'k', 0xdb, 0xff, 0xff, 0xff, 0xff],
        b"abc".to_vec(),
    ]
    .concat();
    assert_refused("string.msgpack", &bytes, "runs past the end of the file");
}

#[test]
fn messagepack_binary_length_beyond_the_file_is_refused() {
    let bytes = [
        vec![0x81, 0xa1, b'k', 0xc6, 0x7f, 0xff, 0xff, 0xff],
        vec![1, 2],
    ]
    .concat();
    assert_refused("bin.msgpack", &bytes, "runs past the end of the file");
}

#[test]
fn messagepack_recursion_is_refused_at_the_depth_limit() {
    let mut bytes = vec![0x81, 0xa1, b'k'];
    bytes.extend(std::iter::repeat_n(0x91, 5_000));
    bytes.push(0x01);
    assert_refused("deep.msgpack", &bytes, "deeper than the supported depth");
}

#[test]
fn messagepack_nested_maps_are_refused_at_the_depth_limit() {
    let mut bytes = Vec::new();
    for _ in 0..1_000 {
        bytes.extend([0x81, 0xa1, b'k']);
    }
    bytes.push(0x01);
    assert_refused("deepmap.msgpack", &bytes, "deeper than the supported depth");
}

#[test]
fn messagepack_non_string_keys_are_refused() {
    assert_refused(
        "key.msgpack",
        &[0x81, 0x01, 0x02],
        "a map key is not a string",
    );
    assert_refused(
        "binkey.msgpack",
        &[0x81, 0xc4, 0x01, 0x41, 0x02],
        "a map key is not a string",
    );
}

#[test]
fn messagepack_duplicate_keys_are_refused() {
    let bytes = mp_array(&[mp_map(&[("a", vec![1]), ("a", vec![2])])]);
    assert_refused(
        "dup.msgpack",
        &bytes,
        "the key 'a' appears twice in one map",
    );
}

#[test]
fn messagepack_duplicate_keys_inside_a_nested_map_are_refused() {
    let nested = mp_map(&[("x", vec![1]), ("x", vec![2])]);
    let bytes = mp_array(&[mp_map(&[("a", nested)])]);
    assert_refused(
        "dupnested.msgpack",
        &bytes,
        "the key 'x' appears twice in one map",
    );
}

#[test]
fn messagepack_records_that_are_not_maps_are_refused() {
    assert_refused("scalar.msgpack", &[0x91, 0x05], "a record is not a map");
    assert_refused(
        "start.msgpack",
        &[0x05],
        "expected an array of maps or a stream of maps",
    );
}

#[test]
fn messagepack_unknown_extensions_and_reserved_bytes_are_refused() {
    let unknown = mp_array(&[mp_map(&[("a", vec![0xd4, 0x05, 0x00])])]);
    assert_refused("ext.msgpack", &unknown, "extension type 5 is not supported");
    let reserved = mp_array(&[mp_map(&[("a", vec![0xc1])])]);
    assert_refused("reserved.msgpack", &reserved, "never uses");
}

#[test]
fn messagepack_timestamps_with_bad_sizes_or_nanoseconds_are_refused() {
    let size = mp_array(&[mp_map(&[("a", vec![0xc7, 3, 0xff, 1, 2, 3])])]);
    assert_refused("size.msgpack", &size, "holds 3 bytes instead of 4, 8 or 12");
    let nanos = [
        vec![0xc7, 12, 0xff],
        1_000_000_000u32.to_be_bytes().to_vec(),
        vec![0; 8],
    ]
    .concat();
    let bytes = mp_array(&[mp_map(&[("a", nanos)])]);
    assert_refused("nanos.msgpack", &bytes, "nanosecond field");
}

#[test]
fn messagepack_nan_and_infinity_are_refused() {
    let nan = [vec![0xcb], f64::NAN.to_be_bytes().to_vec()].concat();
    let bytes = mp_array(&[mp_map(&[("a", nan)])]);
    assert_refused("nan.msgpack", &bytes, "NaN or infinite");
}

#[test]
fn messagepack_invalid_utf8_is_refused() {
    let bytes = mp_array(&[mp_map(&[("a", vec![0xa2, 0xc3, 0x28])])]);
    assert_refused("utf8.msgpack", &bytes, "not valid UTF-8");
}

#[test]
fn messagepack_truncated_files_and_trailing_data_are_refused() {
    let whole = mp_array(&[mp_map(&[("a", mp_str("hello"))])]);
    assert_refused(
        "cut.msgpack",
        &whole[..whole.len() - 2],
        "runs past the end of the file",
    );
    let trailing = [whole, vec![0x00]].concat();
    assert_refused(
        "trail.msgpack",
        &trailing,
        "data follows the end of the array",
    );
}

#[test]
fn an_empty_binary_file_is_refused_as_empty() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["empty.msgpack", "empty.bson", "empty.cbor"] {
        let message = refusal(&write(dir.path(), name, b""));
        assert!(
            message.to_lowercase().contains("empty"),
            "{name}: {message}"
        );
    }
}

#[test]
fn an_empty_array_is_refused_as_empty() {
    assert_refused("none.msgpack", &[0x90], "contains no data");
    assert_refused("none.cbor", &[0x80], "contains no data");
}

#[test]
fn cbor_array_length_beyond_the_file_is_refused_before_allocation() {
    assert_refused(
        "huge.cbor",
        &[0x9a, 0xff, 0xff, 0xff, 0xff, 0xa0],
        "declares 4294967295 elements but the file is shorter",
    );
    let nested = [
        vec![0x81, 0xa1, 0x61, b'k', 0x9b],
        u64::MAX.to_be_bytes().to_vec(),
    ]
    .concat();
    assert_refused(
        "hugenested.cbor",
        &[vec![0x81], nested[1..].to_vec()].concat(),
        "elements but the file is shorter",
    );
}

#[test]
fn cbor_string_length_beyond_the_file_is_refused() {
    let bytes = [
        vec![0x81, 0xa1, 0x61, b'k', 0x7a, 0xff, 0xff, 0xff, 0xff],
        b"abc".to_vec(),
    ]
    .concat();
    assert_refused("string.cbor", &bytes, "runs past the end of the file");
}

#[test]
fn cbor_recursion_is_refused_at_the_depth_limit() {
    let mut bytes = vec![0x81, 0xa1, 0x61, b'k'];
    bytes.extend(std::iter::repeat_n(0x81, 5_000));
    bytes.push(0x01);
    assert_refused("deep.cbor", &bytes, "deeper than the supported depth");
}

#[test]
fn cbor_unterminated_indefinite_items_are_refused_without_running_away() {
    let bytes = [vec![0x81, 0xbf], cb_text("k"), cb_head(0, 1)].concat();
    assert_refused("open.cbor", &bytes, "runs past the end of the file");
    let list = [vec![0x81, 0xa1, 0x61, b'k', 0x9f], vec![0x01; 64]].concat();
    assert_refused("openlist.cbor", &list, "runs past the end of the file");
}

#[test]
fn cbor_unsupported_tags_and_big_numbers_are_refused() {
    let bignum = cb_array(&[cb_map(&[("n", [cb_head(6, 2), vec![0x41, 0x01]].concat())])]);
    assert_refused("bignum.cbor", &bignum, "tag 2 is not supported");
    let decimal = cb_array(&[cb_map(&[(
        "n",
        [cb_head(6, 4), cb_array(&[cb_head(0, 1), cb_head(0, 2)])].concat(),
    )])]);
    assert_refused("decimal.cbor", &decimal, "tag 4 is not supported");
    let wrong = cb_array(&[cb_map(&[("n", [cb_head(6, 1), cb_text("x")].concat())])]);
    assert_refused("wrongtag.cbor", &wrong, "tag 1 must wrap");
    let bad_date = cb_array(&[cb_map(&[(
        "n",
        [cb_head(6, 0), cb_text("yesterday")].concat(),
    )])]);
    assert_refused("baddate.cbor", &bad_date, "RFC 3339");
}

#[test]
fn cbor_non_string_keys_and_duplicates_are_refused() {
    let key = [vec![0x81, 0xa1], cb_head(0, 1), cb_head(0, 2)].concat();
    assert_refused("key.cbor", &key, "a map key is not a string");
    let dup = cb_array(&[cb_map(&[("a", cb_head(0, 1)), ("a", cb_head(0, 2))])]);
    assert_refused("dup.cbor", &dup, "the key 'a' appears twice in one map");
}

#[test]
fn cbor_reserved_values_and_stray_breaks_are_refused() {
    let reserved = cb_array(&[cb_map(&[("a", vec![0x1c])])]);
    assert_refused("reserved.cbor", &reserved, "reserved");
    let stray = cb_array(&[cb_map(&[("a", vec![0xff])])]);
    assert_refused("stray.cbor", &stray, "break");
    let simple = cb_array(&[cb_map(&[("a", vec![0xf8, 0x20])])]);
    assert_refused("simple.cbor", &simple, "simple value");
}

#[test]
fn cbor_records_that_are_not_maps_and_trailing_data_are_refused() {
    assert_refused(
        "scalar.cbor",
        &cb_array(&[cb_head(0, 5)]),
        "a record is not a map",
    );
    assert_refused("start.cbor", &cb_head(0, 5), "expected an array of maps");
    let trailing = [cb_array(&[cb_map(&[("a", cb_head(0, 1))])]), vec![0x00]].concat();
    assert_refused("trail.cbor", &trailing, "data follows the end of the array");
}

#[test]
fn cbor_infinity_is_refused() {
    let inf = [vec![0xfb], f64::INFINITY.to_be_bytes().to_vec()].concat();
    let bytes = cb_array(&[cb_map(&[("a", inf)])]);
    assert_refused("inf.cbor", &bytes, "NaN or infinite");
}

#[test]
fn bson_document_lengths_outside_the_file_or_below_the_minimum_are_refused() {
    assert_refused("short.bson", &[3, 0, 0, 0, 0], "below the minimum of 5");
    assert_refused(
        "beyond.bson",
        &[0xff, 0xff, 0xff, 0x7f, 0x00],
        "runs past the end of the file",
    );
}

#[test]
fn bson_document_larger_than_the_record_limit_is_refused() {
    let length = 17 * 1024 * 1024;
    let mut bytes = vec![0u8; length];
    bytes[..4].copy_from_slice(&(length as i32).to_le_bytes());
    assert_refused("big.bson", &bytes, "larger than the 16777216-byte limit");
}

#[test]
fn bson_unsupported_element_types_are_refused() {
    let regex = bson_doc(&[(0x0b, "r", b"a\0i\0".to_vec())]);
    assert_refused("regex.bson", &regex, "element type 0x0b is not supported");
    let minkey = bson_doc(&[(0xff, "m", vec![])]);
    assert_refused("minkey.bson", &minkey, "element type 0xff is not supported");
}

#[test]
fn bson_damaged_documents_are_refused() {
    let mut unterminated = bson_doc(&[(0x02, "s", bson_string("abc"))]);
    let last = unterminated.len() - 1;
    unterminated[last] = 0x01;
    assert_refused("terminator.bson", &unterminated, "not terminated");
    let mut string = bson_doc(&[(0x02, "s", bson_string("abc"))]);
    let nul = string.len() - 2;
    string[nul] = b'x';
    assert_refused("string.bson", &string, "not terminated");
    let bad_bool = bson_doc(&[(0x08, "b", vec![2])]);
    assert_refused("bool.bson", &bad_bool, "neither 0 nor 1");
}

#[test]
fn bson_nested_documents_that_overrun_their_parent_are_refused() {
    let inner = bson_doc(&[(0x10, "k", 1i32.to_le_bytes().to_vec())]);
    let mut doc = bson_doc(&[(0x03, "o", inner)]);
    let nested_length = doc.len() - 4 - 4;
    let marker = doc.iter().position(|b| *b == b'o').unwrap() + 2;
    doc[marker..marker + 4].copy_from_slice(&(nested_length as i32 + 100).to_le_bytes());
    assert_refused("overrun.bson", &doc, "runs past the end of its parent");
}

#[test]
fn bson_duplicate_names_and_truncated_streams_are_refused() {
    let dup = bson_doc(&[
        (0x10, "a", 1i32.to_le_bytes().to_vec()),
        (0x10, "a", 2i32.to_le_bytes().to_vec()),
    ]);
    assert_refused("dup.bson", &dup, "the key 'a' appears twice in one map");
    let whole = bson_doc(&[(0x10, "a", 1i32.to_le_bytes().to_vec())]);
    assert_refused(
        "cut.bson",
        &whole[..whole.len() - 3],
        "runs past the end of the file",
    );
}

#[test]
fn bson_invalid_utf8_names_are_refused() {
    let mut doc = bson_doc(&[(0x0a, "ab", vec![])]);
    let at = doc.iter().position(|b| *b == b'a').unwrap();
    doc[at] = 0xff;
    assert_refused("name.bson", &doc, "not valid UTF-8");
}

#[test]
fn cbor_reader_bounds_its_recursion() {
    let mut value = [0xd9, 0xd9, 0xf7].repeat(100_000);
    value.push(0x00);
    let bytes = cb_array(&[cb_map(&[("a", value)])]);
    assert_refused("bounded.cbor", &bytes, "deeper than the supported depth");
}

#[test]
fn cbor_reader_refuses_one_wrapper_past_the_supported_depth() {
    let mut value = [0xd9, 0xd9, 0xf7].repeat(129);
    value.push(0x00);
    let bytes = cb_array(&[cb_map(&[("a", value)])]);
    assert_refused("boundary.cbor", &bytes, "deeper than the supported depth");
}

#[test]
fn cbor_reader_refuses_an_unassigned_simple_value() {
    let bytes = cb_array(&[cb_map(&[("a", vec![0xfc, 0, 0, 0, 0, 0, 0, 0, 0])])]);
    assert_refused("simple.cbor", &bytes, "a simple value is not supported");
}

#[test]
fn cbor_reader_bounds_the_values_of_one_record() {
    let items = 1 << 20;
    let value = [cb_head(4, items), vec![0x00; items as usize]].concat();
    let bytes = cb_array(&[cb_map(&[("a", value)])]);
    assert_refused("many.cbor", &bytes, "a record holds more than");
}

#[test]
fn bson_old_binary_refuses_missing_or_inconsistent_inner_lengths() {
    for payload in [
        vec![3, 0, 0, 0, 2, 0, 0, 0],
        vec![4, 0, 0, 0, 2, 255, 255, 255, 255],
        vec![4, 0, 0, 0, 2, 1, 0, 0, 0],
        vec![5, 0, 0, 0, 2, 0, 0, 0, 0, 42],
    ] {
        let doc = bson_doc(&[(0x05, "old", payload)]);
        assert_refused("length.bson", &doc, "invalid inner length");
    }
}
