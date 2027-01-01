use super::support::{
    bson_doc, bson_string, cb_array, cb_head, cb_map, cb_text, mp_array, mp_map, mp_str, rows,
    write,
};
use serde_json::json;

fn mp_record(id: u8, name: &str) -> Vec<u8> {
    mp_map(&[("id", vec![id]), ("name", mp_str(name))])
}

fn cb_record(id: u8, name: &str) -> Vec<u8> {
    cb_map(&[("id", cb_head(0, u64::from(id))), ("name", cb_text(name))])
}

fn bson_record(id: i32, name: &str) -> Vec<u8> {
    bson_doc(&[
        (0x10, "id", id.to_le_bytes().to_vec()),
        (0x02, "name", bson_string(name)),
    ])
}

fn expected() -> Vec<serde_json::Value> {
    vec![json!({"id":1,"name":"a"}), json!({"id":2,"name":"b"})]
}

#[test]
fn messagepack_reads_an_array_of_maps() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = mp_array(&[mp_record(1, "a"), mp_record(2, "b")]);
    assert_eq!(rows(&write(dir.path(), "a.msgpack", &bytes)), expected());
}

#[test]
fn messagepack_reads_a_stream_of_maps_and_the_mpk_spelling() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = [mp_record(1, "a"), mp_record(2, "b")].concat();
    assert_eq!(rows(&write(dir.path(), "a.mpk", &bytes)), expected());
}

#[test]
fn messagepack_reads_a_wide_array_header() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = vec![0xdc, 0x00, 0x11];
    for index in 0..17u8 {
        bytes.extend(mp_map(&[("n", vec![index])]));
    }
    let all = rows(&write(dir.path(), "wide.msgpack", &bytes));
    assert_eq!(all.len(), 17);
    assert_eq!(all[16], json!({"n":16}));
}

#[test]
fn cbor_reads_a_definite_array_an_indefinite_array_and_a_sequence() {
    let dir = tempfile::tempdir().unwrap();
    let definite = cb_array(&[cb_record(1, "a"), cb_record(2, "b")]);
    let indefinite = [vec![0x9f], cb_record(1, "a"), cb_record(2, "b"), vec![0xff]].concat();
    let sequence = [cb_record(1, "a"), cb_record(2, "b")].concat();
    for (name, bytes) in [
        ("definite.cbor", definite),
        ("indefinite.cbor", indefinite),
        ("sequence.cbor", sequence),
    ] {
        assert_eq!(rows(&write(dir.path(), name, &bytes)), expected(), "{name}");
    }
}

#[test]
fn cbor_accepts_the_self_describing_tag() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = [
        vec![0xd9, 0xd9, 0xf7],
        cb_array(&[cb_record(1, "a"), cb_record(2, "b")]),
    ]
    .concat();
    assert_eq!(rows(&write(dir.path(), "tagged.cbor", &bytes)), expected());
}

#[test]
fn bson_reads_a_stream_of_documents() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = [bson_record(1, "a"), bson_record(2, "b")].concat();
    assert_eq!(rows(&write(dir.path(), "dump.bson", &bytes)), expected());
}

#[test]
fn more_than_one_batch_of_records_is_read_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let count = 20_000usize;
    let mut bytes = Vec::new();
    for index in 0..count {
        bytes.extend(bson_doc(&[(
            0x12,
            "n",
            (index as i64).to_le_bytes().to_vec(),
        )]));
    }
    let all = rows(&write(dir.path(), "many.bson", &bytes));
    assert_eq!(all.len(), count);
    assert_eq!(all[count - 1], json!({"n": count - 1}));
}

#[test]
fn a_key_first_seen_late_is_a_columns_worth_of_null_not_a_loss() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = [
        bson_doc(&[(0x10, "a", 1i32.to_le_bytes().to_vec())]),
        bson_doc(&[
            (0x10, "a", 2i32.to_le_bytes().to_vec()),
            (0x10, "b", 3i32.to_le_bytes().to_vec()),
        ]),
    ]
    .concat();
    assert_eq!(
        rows(&write(dir.path(), "late.bson", &bytes)),
        vec![json!({"a":1,"b":null}), json!({"a":2,"b":3})]
    );
}

#[test]
fn bson_old_binary_strips_only_the_inner_length() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = bson_doc(&[
        (0x05, "old", b"\x09\0\0\0\x02\x05\0\0\0hello".to_vec()),
        (0x05, "empty", b"\x04\0\0\0\x02\0\0\0\0".to_vec()),
        (0x05, "plain", b"\x09\0\0\0\0\x05\0\0\0hello".to_vec()),
    ]);
    assert_eq!(
        rows(&write(dir.path(), "old.bson", &bytes)),
        vec![json!({"old":"base64:aGVsbG8=", "empty":"base64:", "plain":"base64:BQAAAGhlbGxv"})]
    );
}
