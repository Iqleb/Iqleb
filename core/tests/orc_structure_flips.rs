use crate::orc_hardening_support::{assert_damaged, convert_to_text};
use crate::orc_support_files::{copy_to, fixture_path};
use iqleb_core::{inspect, OutputFormat};

const FLIPPED: &[(&str, &str, &[usize])] = &[
    ("orc-hardening/empty-struct", "es_list.orc", &[160]),
    ("orc-hardening/empty-struct", "es_nested.orc", &[224]),
    ("orc-invalid-text", "nested_list.orc", &[77]),
    ("orc-invalid-text", "nested_value.orc", &[85]),
    (
        "orc-hardening/null-root-union",
        "null_root_rows.orc",
        &[73, 74],
    ),
];

const KIND_FLIPS: &[(&str, &str, usize)] = &[
    ("orc-invalid-text", "nested_key.orc", 411),
    ("orc-invalid-text", "nested_struct.orc", 411),
    ("orc-invalid-text", "nested_value.orc", 469),
    ("orc-writer-zone", "pst.orc", 211),
];

const KIND_BIT: u8 = 1;

fn assert_flip_refused(folder: &str, name: &str, offset: usize, bit: u8) {
    let dir = tempfile::tempdir().expect("create scratch directory");
    let path = copy_to(dir.path(), &fixture_path(folder, name));
    let mut bytes = std::fs::read(&path).expect("read fixture");
    bytes[offset] ^= 1 << bit;
    std::fs::write(&path, bytes).expect("write flipped fixture");
    let what = format!("{name} offset {offset} bit {bit}");
    let converted = convert_to_text(&path, OutputFormat::Csv).unwrap_err();
    assert_damaged(&converted, &what);
    assert_damaged(&inspect(&path, None).unwrap_err(), &what);
}

fn assert_every_flip_refused(folder: &str, name: &str, offsets: &[usize]) {
    for &offset in offsets {
        for bit in 0..8 {
            assert_flip_refused(folder, name, offset, bit);
        }
    }
}

#[test]
fn the_unflipped_fixtures_convert() {
    for &(folder, name, _) in FLIPPED {
        let dir = tempfile::tempdir().expect("create scratch directory");
        let path = copy_to(dir.path(), &fixture_path(folder, name));
        convert_to_text(&path, OutputFormat::Csv).unwrap_or_else(|error| panic!("{name}: {error}"));
    }
}

#[test]
fn a_flip_in_a_stripe_footer_stream_entry_is_refused() {
    for &(folder, name, offsets) in &FLIPPED[..4] {
        assert_every_flip_refused(folder, name, offsets);
    }
}

#[test]
fn a_flip_in_a_compression_chunk_header_is_refused() {
    let (folder, name, offsets) = FLIPPED[4];
    assert_every_flip_refused(folder, name, offsets);
}

#[test]
fn a_type_kind_that_turns_a_v2_integer_column_into_a_byte_column_is_refused() {
    for &(folder, name, offset) in KIND_FLIPS {
        assert_flip_refused(folder, name, offset, KIND_BIT);
    }
}
