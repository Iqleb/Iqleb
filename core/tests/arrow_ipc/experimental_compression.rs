use super::legacy_messages::{
    assemble, int64_part, stored_uncompressed, Counts, Layout, Part, LEGACY_KEY,
};
use super::support::*;
use crate::common::write_file;
use arrow::datatypes::{DataType, Field, Schema};
use arrow::ipc::{CompressionType, MetadataVersion};
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use std::collections::HashMap;
use std::path::PathBuf;

const REFUSAL: &str = "it was compressed by pyarrow 0.17, before the Arrow format had a compression field, and Iqleb does not read that layout — save it again with pyarrow 1.0 or later.";

fn fixture() -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/arrow-experimental-compression/pyarrow_0_17_lz4.feather");
    std::fs::read(path).unwrap()
}

fn with_value(value: &[u8; 3]) -> Vec<u8> {
    let mut data = fixture();
    let at = data.windows(3).position(|w| w == b"LZ4").unwrap();
    data[at..at + 3].copy_from_slice(value);
    data
}

fn marked() -> HashMap<String, String> {
    metadata(&[(LEGACY_KEY, "LZ4")])
}

fn int_schema() -> Schema {
    Schema::new(vec![Field::new("a", DataType::Int64, false)])
}

fn layout(version: MetadataVersion, parts: Vec<Part>) -> Layout {
    Layout {
        version,
        schema: int_schema(),
        schema_message_metadata: HashMap::new(),
        parts,
        counts: Counts::Aligned,
    }
}

fn five(metadata: HashMap<String, String>) -> Part {
    int64_part(&[0, 1, 2, 3, 4], metadata)
}

fn outcome(name: &str, data: &[u8]) -> Result<Vec<serde_json::Value>, String> {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), name, data);
    let output = dir.path().join("out.jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    let scrub = |e: iqleb_core::IqlebError| {
        e.to_string()
            .replace(&dir.path().display().to_string(), "<dir>")
    };
    let converted = convert(&input, &output, &options, |_| {}).map_err(scrub);
    let inspected = iqleb_core::inspect(&input, None).map_err(scrub);
    match (converted, inspected) {
        (Ok(_), Ok(_)) => Ok(jsonl_cells(&input, "a")),
        (Err(error), Err(other)) => {
            assert_eq!(error, other, "{name}");
            Err(error)
        }
        (convert, inspect) => panic!("{name}: convert {convert:?} but inspect {inspect:?}"),
    }
}

fn values(cells: Vec<serde_json::Value>) -> Vec<i64> {
    cells.iter().map(|v| v.as_i64().unwrap()).collect()
}

fn assert_refused(name: &str, data: &[u8]) {
    let error = outcome(name, data).expect_err(name);
    assert!(error.contains(REFUSAL), "{name}: {error}");
    assert!(error.contains(name), "{name}: {error}");
}

#[test]
fn the_pyarrow_0_17_lz4_file_is_refused_instead_of_read_as_raw_bytes() {
    assert_refused("v017.feather", &fixture());
}

#[test]
fn the_refusal_names_the_legacy_compression_for_every_value_of_the_key() {
    for value in [b"lz4", b"ZST", b"FOO"] {
        assert_refused("v017.feather", &with_value(value));
    }
}

#[test]
fn a_file_named_like_another_sentence_still_gets_the_legacy_sentence() {
    for name in [
        "the footer or schema of the Arrow IPC file is damaged.feather",
        "it is a Feather V1 file.feather",
    ] {
        assert_refused(name, &fixture());
    }
}

#[test]
fn a_rebuilt_version_4_file_with_the_key_is_refused() {
    let data = assemble(&layout(MetadataVersion::V4, vec![five(marked())]));
    assert_refused("rebuilt.feather", &data);
}

#[test]
fn the_key_on_any_batch_of_the_file_refuses_it() {
    let clean = || five(HashMap::new());
    for parts in [
        vec![clean(), five(marked())],
        vec![five(marked()), clean()],
        vec![clean(), clean(), five(marked())],
    ] {
        assert_refused(
            "later.feather",
            &assemble(&layout(MetadataVersion::V4, parts)),
        );
    }
}

#[test]
fn the_same_batches_without_the_key_convert_to_their_exact_values() {
    let data = assemble(&layout(
        MetadataVersion::V4,
        vec![five(HashMap::new()), five(HashMap::new())],
    ));
    assert_eq!(
        values(outcome("plain.feather", &data).unwrap()),
        [0, 1, 2, 3, 4, 0, 1, 2, 3, 4]
    );
}

#[test]
fn the_key_in_a_version_5_file_is_not_the_marker_and_the_file_converts() {
    let data = assemble(&layout(MetadataVersion::V5, vec![five(marked())]));
    assert_eq!(
        values(outcome("v5.feather", &data).unwrap()),
        [0, 1, 2, 3, 4]
    );
}

#[test]
fn a_version_5_file_with_the_key_and_trailing_bytes_gives_the_result_of_the_same_file_without_it() {
    for trailing in [0usize, 3, 64] {
        let build = |metadata| {
            let mut data = assemble(&layout(MetadataVersion::V5, vec![five(metadata)]));
            data.extend(vec![0u8; trailing]);
            data
        };
        assert_eq!(
            outcome("t.feather", &build(marked())),
            outcome("t.feather", &build(HashMap::new())),
            "{trailing} trailing bytes"
        );
    }
}

#[test]
fn a_batch_with_a_body_compression_field_ignores_the_key_as_pyarrow_does() {
    for codec in [CompressionType::LZ4_FRAME, CompressionType::ZSTD] {
        let mut part = five(marked());
        part.compression = Some(codec);
        part.buffers = part
            .buffers
            .iter()
            .map(|buffer| stored_uncompressed(buffer))
            .collect();
        let data = assemble(&layout(MetadataVersion::V4, vec![part]));
        assert_eq!(
            values(outcome("both.feather", &data).unwrap()),
            [0, 1, 2, 3, 4],
            "{codec:?}"
        );
    }
}

#[test]
fn the_key_on_the_schema_message_alone_does_not_refuse_the_file() {
    let mut file = layout(MetadataVersion::V4, vec![five(HashMap::new())]);
    file.schema_message_metadata = marked();
    assert_eq!(
        values(outcome("schema_key.feather", &assemble(&file)).unwrap()),
        [0, 1, 2, 3, 4]
    );
}

fn dictionary_part(id: i64, nulls: i64, metadata: HashMap<String, String>) -> Part {
    Part {
        views: 0,
        dictionary: Some(id),
        delta: false,
        rows: 2,
        nodes: vec![(2, nulls)],
        buffers: vec![
            Vec::new(),
            [0i32, 1, 2].iter().flat_map(|v| v.to_le_bytes()).collect(),
            b"xy".to_vec(),
        ],
        compression: None,
        metadata,
    }
}

fn dictionary_file(
    version: MetadataVersion,
    columns: usize,
    dictionaries: Vec<Part>,
    compression: Option<CompressionType>,
) -> Vec<u8> {
    let fields = (0..columns)
        .map(|column| {
            #[allow(deprecated)]
            Field::new_dict(
                ["a", "b"][column],
                DataType::Dictionary(Box::new(DataType::Int8), Box::new(DataType::Utf8)),
                false,
                column as i64,
                false,
            )
        })
        .collect::<Vec<_>>();
    let indices = Part {
        views: 0,
        dictionary: None,
        delta: false,
        rows: 3,
        nodes: vec![(3, 0); columns],
        buffers: (0..columns)
            .flat_map(|_| [Vec::new(), vec![0, 1, 0]])
            .collect(),
        compression,
        metadata: HashMap::new(),
    };
    let mut parts = dictionaries;
    parts.push(indices);
    assemble(&Layout {
        version,
        schema: Schema::new(fields),
        schema_message_metadata: HashMap::new(),
        parts,
        counts: Counts::Aligned,
    })
}

#[test]
fn a_dictionary_batch_carrying_the_key_refuses_the_file() {
    let data = dictionary_file(
        MetadataVersion::V4,
        1,
        vec![dictionary_part(0, 0, marked())],
        None,
    );
    assert_refused("dictionary.feather", &data);
}

#[test]
fn the_key_on_either_of_two_dictionary_batches_refuses_the_file() {
    for (first, second) in [
        (marked(), HashMap::new()),
        (HashMap::new(), marked()),
        (marked(), marked()),
    ] {
        let data = dictionary_file(
            MetadataVersion::V4,
            2,
            vec![dictionary_part(0, 0, first), dictionary_part(1, 0, second)],
            None,
        );
        assert_refused("two_dictionaries.feather", &data);
    }
}

#[test]
fn two_dictionary_batches_without_the_key_convert() {
    let data = dictionary_file(
        MetadataVersion::V4,
        2,
        vec![
            dictionary_part(0, 0, HashMap::new()),
            dictionary_part(1, 0, HashMap::new()),
        ],
        None,
    );
    assert!(outcome("two_plain.feather", &data).is_ok());
}

#[test]
fn the_legacy_sentence_wins_over_a_damaged_column_in_the_same_batch() {
    let mut record = five(marked());
    record.nodes = vec![(5, 9)];
    assert_refused(
        "damaged_record.feather",
        &assemble(&layout(MetadataVersion::V4, vec![record])),
    );
    let data = dictionary_file(
        MetadataVersion::V4,
        1,
        vec![dictionary_part(0, 9, marked())],
        None,
    );
    assert_refused("damaged_dictionary.feather", &data);
}

#[test]
fn another_arrow_key_is_not_the_legacy_marker() {
    for key in [
        "ARROW:other",
        "ARROW:experimental_compressioN",
        "experimental_compression",
    ] {
        let data = assemble(&layout(
            MetadataVersion::V4,
            vec![five(metadata(&[(key, "LZ4")]))],
        ));
        assert_eq!(
            values(outcome("other_key.feather", &data).unwrap()),
            [0, 1, 2, 3, 4],
            "{key}"
        );
    }
}

#[test]
fn a_version_3_message_with_the_key_gives_the_result_of_the_same_file_without_it() {
    let build = |metadata| assemble(&layout(MetadataVersion::V3, vec![five(metadata)]));
    let with_key = outcome("v3.feather", &build(marked()));
    assert_eq!(with_key, outcome("v3.feather", &build(HashMap::new())));
    assert!(!format!("{with_key:?}").contains("pyarrow 0.17"));
}

#[test]
fn a_directory_named_like_a_feather_file_keeps_its_own_sentence() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("dir.feather");
    std::fs::create_dir(&input).unwrap();
    let error = iqleb_core::inspect(&input, None).unwrap_err().to_string();
    assert!(!error.contains("pyarrow 0.17"), "{error}");
}

#[test]
fn the_key_beside_other_message_keys_refuses_the_file_and_other_keys_alone_do_not() {
    let beside = metadata(&[("a", "1"), (LEGACY_KEY, "LZ4"), ("z", "2")]);
    assert_refused(
        "beside.feather",
        &assemble(&layout(MetadataVersion::V4, vec![five(beside)])),
    );
    let others = metadata(&[("a", "1"), ("z", "2")]);
    let data = assemble(&layout(MetadataVersion::V4, vec![five(others)]));
    assert_eq!(
        values(outcome("others.feather", &data).unwrap()),
        [0, 1, 2, 3, 4]
    );
}
