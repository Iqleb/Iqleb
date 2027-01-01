use crate::common;
use crate::common::options::options_for;
use crate::common::parquet_footer::parquet_bytes;

use arrow::array::{
    ArrayRef, FixedSizeListArray, LargeStringArray, ListBuilder, RecordBatch, StringArray,
    StringBuilder, StringViewArray,
};
use arrow::datatypes::{DataType, Field};
use iqleb_core::{IqlebError, OutputFormat};
use parquet::basic::{Compression, Encoding, ZstdLevel};
use parquet::data_type::{ByteArray, ByteArrayType, Int64Type};
use parquet::file::properties::{EnabledStatistics, WriterProperties, WriterVersion};
use parquet::file::writer::SerializedFileWriter;
use parquet::schema::parser::parse_message_type;
use parquet::schema::types::ColumnPath;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const ROWS: usize = 6;
const HEAD: &[u8] = b"ab\xe2\x82";
const TAIL: &[u8] = b"\xac cd";
const OUTPUTS: [OutputFormat; 5] = [
    OutputFormat::Csv,
    OutputFormat::Jsonl,
    OutputFormat::Xlsx,
    OutputFormat::Parquet,
    OutputFormat::Arrow,
];

enum Leaf {
    Ids(usize),
    Text(Vec<Vec<u8>>),
    Listed(Vec<Vec<u8>>),
    Lists(Vec<Vec<Vec<u8>>>),
}

fn texts(split_at: Option<usize>) -> Vec<Vec<u8>> {
    texts_of(ROWS, split_at)
}

fn texts_of(rows: usize, split_at: Option<usize>) -> Vec<Vec<u8>> {
    (0..rows)
        .map(|row| match split_at {
            Some(at) if row == at => HEAD.to_vec(),
            Some(at) if row == at + 1 => TAIL.to_vec(),
            _ => format!("value{row}").into_bytes(),
        })
        .collect()
}

fn write(schema: &str, properties: WriterProperties, leaves: Vec<Leaf>) -> Vec<u8> {
    let schema = Arc::new(parse_message_type(schema).unwrap());
    let mut bytes = Vec::new();
    let mut writer = SerializedFileWriter::new(&mut bytes, schema, Arc::new(properties)).unwrap();
    let mut group = writer.next_row_group().unwrap();
    for leaf in leaves {
        let mut column = group.next_column().unwrap().unwrap();
        match leaf {
            Leaf::Ids(rows) => {
                let ids: Vec<i64> = (0..rows as i64).collect();
                column
                    .typed::<Int64Type>()
                    .write_batch(&ids, None, None)
                    .unwrap();
            }
            Leaf::Text(values) => {
                let values: Vec<ByteArray> = values.into_iter().map(ByteArray::from).collect();
                column
                    .typed::<ByteArrayType>()
                    .write_batch(&values, None, None)
                    .unwrap();
            }
            Leaf::Listed(values) => {
                let levels = vec![1i16; values.len()];
                let rep = vec![0i16; values.len()];
                let values: Vec<ByteArray> = values.into_iter().map(ByteArray::from).collect();
                column
                    .typed::<ByteArrayType>()
                    .write_batch(&values, Some(&levels), Some(&rep))
                    .unwrap();
            }
            Leaf::Lists(rows) => {
                let levels: Vec<i16> = rows.iter().flatten().map(|_| 1).collect();
                let rep: Vec<i16> = rows
                    .iter()
                    .flat_map(|row| (0..row.len()).map(|at| i16::from(at > 0)))
                    .collect();
                let values: Vec<ByteArray> =
                    rows.into_iter().flatten().map(ByteArray::from).collect();
                column
                    .typed::<ByteArrayType>()
                    .write_batch(&values, Some(&levels), Some(&rep))
                    .unwrap();
            }
        }
        column.close().unwrap();
    }
    group.close().unwrap();
    writer.close().unwrap();
    bytes
}

fn properties(
    version: WriterVersion,
    compression: Compression,
    encoding: Option<Encoding>,
    column: &str,
) -> WriterProperties {
    let builder = WriterProperties::builder()
        .set_writer_version(version)
        .set_compression(compression);
    match encoding {
        Some(encoding) => builder
            .set_dictionary_enabled(false)
            .set_column_encoding(
                ColumnPath::new(column.split('.').map(String::from).collect()),
                encoding,
            )
            .build(),
        None => builder.build(),
    }
}

fn plain_v2(encoding: Option<Encoding>, column: &str) -> WriterProperties {
    properties(
        WriterVersion::PARQUET_2_0,
        Compression::UNCOMPRESSED,
        encoding,
        column,
    )
}

fn split_encodings() -> [Option<Encoding>; 4] {
    [
        None,
        Some(Encoding::PLAIN),
        Some(Encoding::DELTA_LENGTH_BYTE_ARRAY),
        Some(Encoding::DELTA_BYTE_ARRAY),
    ]
}

const FLAT: &str = "message m { required int64 id; required binary name (UTF8); }";
const LIST: &str = "message m { required int64 id; required group tags (LIST) { repeated group list { required binary element (UTF8); } } }";
const MAP: &str = "message m { required int64 id; required group pairs (MAP) { repeated group key_value { required binary key (UTF8); required binary value (UTF8); } } }";
const SPLIT: [(&[u8], &[u8]); 2] = [(b"abQQ", b"ab\xe2\x82"), (b"Q cd", b"\xac cd")];

fn flat(dir: &Path, name: &str, properties: WriterProperties, values: Vec<Vec<u8>>) -> PathBuf {
    let leaves = vec![Leaf::Ids(values.len()), Leaf::Text(values)];
    common::write_file(dir, name, write(FLAT, properties, leaves))
}

fn is_refusal(error: &IqlebError, prefix: &str) -> bool {
    let message = error.to_string();
    message.starts_with(prefix)
        || (cfg!(debug_assertions) && message.contains("a data page is damaged"))
}

fn assert_refused(path: &Path, column: &str) {
    let prefix = format!(
        "Failed while reading '{}': column '{column}' holds a string that isn't valid UTF-8",
        path.display()
    );
    for to in OUTPUTS {
        let options = options_for(to);
        let output = path.with_extension(format!("out.{}", to.extension()));
        let error: IqlebError =
            iqleb_core::convert(path, &output, &options, |_| {}).expect_err("the file is refused");
        assert!(is_refusal(&error, &prefix), "{error}");
        assert!(!output.exists());
    }
    let error = iqleb_core::inspect(path, None).unwrap_err();
    assert!(is_refusal(&error, &prefix), "{error}");
}

fn assert_place(path: &Path, column: &str, place: &str) {
    if !cfg!(debug_assertions) {
        assert_eq!(
            convert_error(path).to_string(),
            format!(
                "Failed while reading '{}': column '{column}' holds a string that isn't valid UTF-8 ({place}). Iqleb doesn't replace bytes; have the file's writer store the text as UTF-8 and try again",
                path.display()
            )
        );
    }
}

fn assert_converts(path: &Path) {
    for to in OUTPUTS {
        let options = options_for(to);
        let output = path.with_extension(format!("out.{}", to.extension()));
        iqleb_core::convert(path, &output, &options, |_| {}).expect("the file converts");
    }
    let csv = std::fs::read_to_string(path.with_extension("out.csv")).unwrap();
    assert!(csv.contains("value5"), "{csv}");
}

#[test]
fn text_that_is_invalid_per_value_is_refused_in_every_encoding_and_codec() {
    let dir = tempfile::tempdir().unwrap();
    let codecs = [
        Compression::UNCOMPRESSED,
        Compression::SNAPPY,
        Compression::ZSTD(ZstdLevel::default()),
    ];
    for version in [WriterVersion::PARQUET_1_0, WriterVersion::PARQUET_2_0] {
        for (e, encoding) in split_encodings().into_iter().enumerate() {
            for (c, codec) in codecs.iter().enumerate() {
                for split in [0, 2, 4] {
                    let name = format!("f{version:?}{e}{c}{split}.parquet");
                    let properties = properties(version, *codec, encoding, "name");
                    let path = flat(dir.path(), &name, properties, texts(Some(split)));
                    assert_refused(&path, "name");
                    assert_place(&path, "name", &format!("row {}", split + 1));
                }
            }
        }
    }
}

#[test]
fn empty_values_between_the_halves_do_not_hide_the_defect() {
    let dir = tempfile::tempdir().unwrap();
    let mut values = texts(None);
    values[2] = HEAD.to_vec();
    values[3] = Vec::new();
    values[4] = TAIL.to_vec();
    for encoding in [
        Encoding::DELTA_LENGTH_BYTE_ARRAY,
        Encoding::DELTA_BYTE_ARRAY,
        Encoding::PLAIN,
    ] {
        let properties = plain_v2(Some(encoding), "name");
        let path = flat(
            dir.path(),
            &format!("gap{encoding:?}.parquet"),
            properties,
            values.clone(),
        );
        assert_refused(&path, "name");
        if encoding == Encoding::DELTA_LENGTH_BYTE_ARRAY {
            assert_place(&path, "name", "row 3");
        }
    }
}

#[test]
fn a_nested_parquet_text_value_is_checked_per_value() {
    let dir = tempfile::tempdir().unwrap();
    let delta_for = |column: &str| plain_v2(Some(Encoding::DELTA_LENGTH_BYTE_ARRAY), column);
    let bad = texts(Some(2));
    let good = texts(None);

    let bytes = write(
        "message m { required int64 id; required group person { required binary name (UTF8); } }",
        delta_for("person.name"),
        vec![Leaf::Ids(ROWS), Leaf::Text(bad.clone())],
    );
    let path = common::write_file(dir.path(), "struct.parquet", bytes);
    assert_refused(&path, "person.name");
    assert_place(&path, "person.name", "row 3");

    let bytes = write(
        LIST,
        delta_for("tags.list.element"),
        vec![Leaf::Ids(ROWS), Leaf::Listed(bad.clone())],
    );
    let path = common::write_file(dir.path(), "list.parquet", bytes);
    assert_refused(&path, "tags");
    assert_place(&path, "tags", "row 3");

    for (bad_key, column) in [
        (true, "pairs.key_value.key"),
        (false, "pairs.key_value.value"),
    ] {
        let (keys, values) = if bad_key {
            (bad.clone(), good.clone())
        } else {
            (good.clone(), bad.clone())
        };
        let bytes = write(
            MAP,
            delta_for(column),
            vec![Leaf::Ids(ROWS), Leaf::Listed(keys), Leaf::Listed(values)],
        );
        let name = format!("map{bad_key}.parquet");
        let path = common::write_file(dir.path(), &name, bytes);
        assert_refused(&path, "pairs");
        assert_place(&path, "pairs", "row 3");
    }
}

#[test]
fn multibyte_text_across_value_boundaries_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let values: Vec<Vec<u8>> = ["é", "", "€uro", "😀😀", "x", "日本語"]
        .iter()
        .map(|text| format!("{text}value5").into_bytes())
        .collect();
    for encoding in split_encodings() {
        let properties = properties(
            WriterVersion::PARQUET_2_0,
            Compression::SNAPPY,
            encoding,
            "name",
        );
        let path = flat(
            dir.path(),
            &format!("ok{encoding:?}.parquet"),
            properties,
            values.clone(),
        );
        assert_converts(&path);
    }
}

#[test]
fn the_row_of_the_first_bad_value_is_named_across_batches() {
    let dir = tempfile::tempdir().unwrap();
    let rows = 20_000;
    for (encoding, split_at, place) in [
        (Encoding::DELTA_LENGTH_BYTE_ARRAY, 17_000, "row 17001"),
        (Encoding::DELTA_LENGTH_BYTE_ARRAY, 0, "row 1"),
        (Encoding::DELTA_LENGTH_BYTE_ARRAY, 8_191, "row 8192"),
    ] {
        let properties = plain_v2(Some(encoding), "name");
        let path = flat(
            dir.path(),
            &format!("late{split_at}.parquet"),
            properties,
            texts_of(rows, Some(split_at)),
        );
        assert_convert_refused(&path, "name");
        assert_place(&path, "name", place);
    }
}

fn convert_error(path: &Path) -> IqlebError {
    let options = options_for(OutputFormat::Csv);
    iqleb_core::convert(path, &path.with_extension("out.csv"), &options, |_| {})
        .expect_err("the file is refused")
}

fn text_batch(text: StringArray) -> RecordBatch {
    RecordBatch::try_from_iter([("t", Arc::new(text) as ArrayRef)]).unwrap()
}

fn arrow_written(batch: &RecordBatch, swaps: &[(&[u8], &[u8])]) -> Vec<u8> {
    let properties = WriterProperties::builder()
        .set_dictionary_enabled(false)
        .set_encoding(Encoding::DELTA_LENGTH_BYTE_ARRAY)
        .set_writer_version(WriterVersion::PARQUET_2_0)
        .build();
    patched(batch, properties, swaps)
}

fn patched(batch: &RecordBatch, properties: WriterProperties, swaps: &[(&[u8], &[u8])]) -> Vec<u8> {
    let mut bytes = parquet_bytes(batch, Some(properties));
    for (from, to) in swaps {
        let at = bytes
            .windows(from.len())
            .position(|window| window == *from)
            .expect("the swapped bytes are in the file");
        bytes[at..at + to.len()].copy_from_slice(to);
    }
    bytes
}

#[test]
fn large_view_and_fixed_size_list_text_is_checked_per_value() {
    let dir = tempfile::tempdir().unwrap();
    let swaps: [(&[u8], &[u8]); 1] = [(b"abQQQ cd", b"ab\xe2\x82\xac cd")];
    let text = ["x0", "abQQ", "Q cd", "x3"];
    let large: ArrayRef = Arc::new(LargeStringArray::from(text.to_vec()));
    let view: ArrayRef = Arc::new(StringViewArray::from(text.to_vec()));
    let fixed: ArrayRef = Arc::new(
        FixedSizeListArray::try_new(
            Arc::new(Field::new("item", DataType::Utf8, true)),
            2,
            Arc::new(StringArray::from(text.to_vec())),
            None,
        )
        .unwrap(),
    );
    for (name, column, place) in [
        ("large", large, "row 2"),
        ("view", view, "row 2"),
        ("fixed", fixed, "row 1"),
    ] {
        let batch = RecordBatch::try_from_iter([("t", column)]).unwrap();
        let path = common::write_file(
            dir.path(),
            &format!("{name}.parquet"),
            arrow_written(&batch, &swaps),
        );
        assert_refused(&path, "t");
        assert_place(&path, "t", place);
    }
}

fn lists_of(split: bool) -> Vec<Vec<Vec<u8>>> {
    let plain = |from: usize, count: usize| -> Vec<Vec<u8>> {
        (from..from + count)
            .map(|at| format!("value{at}").into_bytes())
            .collect()
    };
    vec![
        plain(0, 3),
        plain(3, 2),
        if split {
            vec![HEAD.to_vec(), TAIL.to_vec()]
        } else {
            plain(5, 2)
        },
    ]
}

#[test]
fn the_first_bad_row_is_named_past_nulls() {
    let dir = tempfile::tempdir().unwrap();
    let text = [
        Some("x0"),
        Some("abQQ"),
        None,
        Some("Q cd"),
        Some("x4"),
        None,
    ];
    let batch = text_batch(StringArray::from(text.to_vec()));
    for (e, encoding) in [
        None,
        Some(Encoding::PLAIN),
        Some(Encoding::DELTA_BYTE_ARRAY),
        Some(Encoding::DELTA_LENGTH_BYTE_ARRAY),
    ]
    .into_iter()
    .enumerate()
    {
        let builder = WriterProperties::builder()
            .set_writer_version(WriterVersion::PARQUET_2_0)
            .set_statistics_enabled(EnabledStatistics::None);
        let properties = match encoding {
            Some(encoding) => builder
                .set_dictionary_enabled(false)
                .set_encoding(encoding)
                .build(),
            None => builder.build(),
        };
        let path = common::write_file(
            dir.path(),
            &format!("nulls{e}.parquet"),
            patched(&batch, properties, &SPLIT),
        );
        assert_refused(&path, "t");
        assert_place(&path, "t", "row 2");
    }
}

#[test]
fn a_dictionary_entry_no_row_uses_is_refused_like_a_used_one() {
    let dir = tempfile::tempdir().unwrap();
    let text = ["x0", "abQQ", "Q cd", "x3"];
    let batch = text_batch(StringArray::from(text.to_vec()));
    let properties = WriterProperties::builder()
        .set_statistics_enabled(EnabledStatistics::None)
        .build();
    let mut bytes = patched(&batch, properties, &SPLIT);
    let indices = [2u8, 3, 0xe4];
    let at = bytes
        .windows(indices.len())
        .position(|window| window == indices)
        .expect("the dictionary indices are in the file");
    bytes[at + 2] = 0xcc;
    let path = common::write_file(dir.path(), "unused.parquet", bytes);
    assert_refused(&path, "t");
    assert_place(&path, "t", "row group 0");
}

#[test]
fn text_made_only_of_whole_characters_per_value_still_converts_with_nulls() {
    let dir = tempfile::tempdir().unwrap();
    let text = [Some("x0"), Some("é"), None, Some("€"), Some("😀"), Some("")];
    let batch = text_batch(StringArray::from(text.to_vec()));
    for dictionary in [true, false] {
        let properties = WriterProperties::builder()
            .set_dictionary_enabled(dictionary)
            .build();
        let path = common::write_file(
            dir.path(),
            &format!("whole{dictionary}.parquet"),
            patched(&batch, properties, &[]),
        );
        let output = path.with_extension("out.csv");
        let options = options_for(OutputFormat::Csv);
        iqleb_core::convert(&path, &output, &options, |_| {}).expect("the file converts");
        let csv = std::fs::read_to_string(&output).unwrap();
        assert!(csv.contains("😀") && csv.contains('€'), "{csv}");
    }
}

#[test]
fn string_value_utf8_boundary_last_value() {
    let dir = tempfile::tempdir().unwrap();
    for encoding in [
        Encoding::PLAIN,
        Encoding::DELTA_LENGTH_BYTE_ARRAY,
        Encoding::DELTA_BYTE_ARRAY,
    ] {
        let mut values = texts(None);
        values[ROWS - 1] = b"ab\xc2".to_vec();
        let path = flat(
            dir.path(),
            &format!("last{encoding:?}.parquet"),
            plain_v2(Some(encoding), "name"),
            values,
        );
        assert_refused(&path, "name");
        assert_place(&path, "name", "row 6");
    }
}

#[test]
fn list_and_map_rows_are_counted_in_rows_not_in_elements() {
    let dir = tempfile::tempdir().unwrap();
    for encoding in [
        Encoding::PLAIN,
        Encoding::DELTA_LENGTH_BYTE_ARRAY,
        Encoding::DELTA_BYTE_ARRAY,
    ] {
        let in_list = |column: &str| plain_v2(Some(encoding), column);
        let bytes = write(
            LIST,
            in_list("tags.list.element"),
            vec![Leaf::Ids(3), Leaf::Lists(lists_of(true))],
        );
        let path = common::write_file(dir.path(), &format!("rows{encoding:?}.parquet"), bytes);
        assert_refused(&path, "tags");
        assert_place(&path, "tags", "row 3");

        for (bad_key, column) in [
            (true, "pairs.key_value.key"),
            (false, "pairs.key_value.value"),
        ] {
            let bytes = write(
                MAP,
                in_list(column),
                vec![
                    Leaf::Ids(3),
                    Leaf::Lists(lists_of(bad_key)),
                    Leaf::Lists(lists_of(!bad_key)),
                ],
            );
            let name = format!("pairs{encoding:?}{bad_key}.parquet");
            let path = common::write_file(dir.path(), &name, bytes);
            assert_refused(&path, "pairs");
            assert_place(&path, "pairs", "row 3");
        }
    }
}

#[test]
fn a_row_in_a_later_row_group_is_named_from_the_start_of_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let text = ["x0", "x1", "x2", "x3", "abQQ", "Q cd"];
    let batch = text_batch(StringArray::from(text.to_vec()));
    let properties = WriterProperties::builder()
        .set_dictionary_enabled(false)
        .set_max_row_group_row_count(Some(3))
        .set_statistics_enabled(EnabledStatistics::None)
        .build();
    let path = common::write_file(
        dir.path(),
        "groups.parquet",
        patched(&batch, properties, &SPLIT),
    );
    assert_refused(&path, "t");
    assert_place(&path, "t", "row 5");
}

#[test]
fn a_split_character_names_the_row_where_it_starts() {
    let dir = tempfile::tempdir().unwrap();
    let big = |tail: &[u8]| [vec![b'x'; 1 << 20], tail.to_vec()].concat();
    let cases: Vec<(&str, Vec<Vec<u8>>, &str)> = vec![
        ("middle", texts(Some(1)), "row 2"),
        ("first", texts(Some(0)), "row 1"),
        ("end", texts(Some(ROWS - 2)), "row 5"),
        (
            "three",
            {
                let mut values = texts(None);
                values[2] = b"ab\xf0".to_vec();
                values[3] = b"\x9f".to_vec();
                values[4] = b"\x98\x80 cd".to_vec();
                values
            },
            "row 3",
        ),
        (
            "big",
            {
                let mut values = texts(None);
                values[1] = big(b"\xe2\x82");
                values[2] = b"\xac cd".to_vec();
                values
            },
            "row 2",
        ),
    ];
    for version in [WriterVersion::PARQUET_1_0, WriterVersion::PARQUET_2_0] {
        for (e, encoding) in split_encodings().into_iter().enumerate() {
            for (name, values, place) in &cases {
                let properties = properties(version, Compression::SNAPPY, encoding, "name");
                let path = flat(
                    dir.path(),
                    &format!("{name}{version:?}{e}.parquet"),
                    properties,
                    values.clone(),
                );
                assert_refused(&path, "name");
                assert_place(&path, "name", place);
            }
        }
    }
}

#[test]
fn a_character_split_across_list_map_and_row_group_rows_names_its_first_row() {
    let dir = tempfile::tempdir().unwrap();
    let rows = |split: bool| -> Vec<Vec<Vec<u8>>> {
        vec![
            vec![
                b"v0".to_vec(),
                if split { HEAD.to_vec() } else { b"v1".to_vec() },
            ],
            vec![
                if split { TAIL.to_vec() } else { b"v2".to_vec() },
                b"v3".to_vec(),
            ],
        ]
    };
    for encoding in split_encodings() {
        let on = |column: &str| plain_v2(encoding, column);
        let bytes = write(
            LIST,
            on("tags.list.element"),
            vec![Leaf::Ids(2), Leaf::Lists(rows(true))],
        );
        let path = common::write_file(dir.path(), &format!("list{encoding:?}.parquet"), bytes);
        assert_refused(&path, "tags");
        assert_place(&path, "tags", "row 1");
        for (split_key, column) in [
            (true, "pairs.key_value.key"),
            (false, "pairs.key_value.value"),
        ] {
            let bytes = write(
                MAP,
                on(column),
                vec![
                    Leaf::Ids(2),
                    Leaf::Lists(rows(split_key)),
                    Leaf::Lists(rows(!split_key)),
                ],
            );
            let name = format!("map{encoding:?}{split_key}.parquet");
            let path = common::write_file(dir.path(), &name, bytes);
            assert_refused(&path, "pairs");
            assert_place(&path, "pairs", "row 1");
        }
    }

    let text = ["x0", "x1", "abQQ", "Q cd", "x4", "x5"];
    let batch = text_batch(StringArray::from(text.to_vec()));
    let properties = WriterProperties::builder()
        .set_dictionary_enabled(false)
        .set_max_row_group_row_count(Some(3))
        .set_statistics_enabled(EnabledStatistics::None)
        .build();
    let path = common::write_file(
        dir.path(),
        "groups_split.parquet",
        patched(&batch, properties, &SPLIT),
    );
    assert_refused(&path, "t");
    assert_place(&path, "t", "row 3");
}

#[test]
fn a_character_split_at_a_row_group_and_batch_boundary_names_its_first_row() {
    let dir = tempfile::tempdir().unwrap();
    let mut text: Vec<String> = (0..8194).map(|row| format!("x{}", row % 10)).collect();
    text[8191] = "abQQ".to_owned();
    text[8192] = "Q cd".to_owned();
    let batch = text_batch(StringArray::from(text));
    let properties = WriterProperties::builder()
        .set_dictionary_enabled(false)
        .set_encoding(Encoding::DELTA_LENGTH_BYTE_ARRAY)
        .set_writer_version(WriterVersion::PARQUET_2_0)
        .set_max_row_group_row_count(Some(8192))
        .set_statistics_enabled(EnabledStatistics::None)
        .build();
    let path = common::write_file(
        dir.path(),
        "boundary.parquet",
        patched(&batch, properties, &SPLIT),
    );
    assert_refused(&path, "t");
    assert_place(&path, "t", "row 8192");
}

#[test]
fn a_dictionary_entry_no_row_uses_is_named_before_a_bad_row_that_starts_after_the_batch() {
    let dir = tempfile::tempdir().unwrap();
    let mut text: Vec<&str> = vec!["x0"; 8194];
    text[8191] = "abQQ";
    text[8192] = "zz";
    let batch = text_batch(StringArray::from(text));
    let properties = WriterProperties::builder()
        .set_max_row_group_row_count(Some(8192))
        .set_statistics_enabled(EnabledStatistics::None)
        .build();
    let swaps: [(&[u8], &[u8]); 2] = [(b"abQQ", b"ab\xe2\x82"), (b"zz", b"\xff\xff")];
    let mut bytes = patched(&batch, properties, &swaps);
    let run = [0xfe, 0x7f, 0x00];
    let at = bytes
        .windows(run.len())
        .position(|window| window == run)
        .expect("the run of the first dictionary index is in the file");
    assert_eq!(bytes[at + 4], 1, "the last index of the group");
    bytes[at + 4] = 0;
    let path = common::write_file(dir.path(), "later_group.parquet", bytes);
    assert_refused(&path, "t");
    assert_place(&path, "t", "row group 0");
}

fn assert_convert_refused(path: &Path, column: &str) {
    let prefix = format!(
        "Failed while reading '{}': column '{column}' holds a string that isn't valid UTF-8",
        path.display()
    );
    let error = convert_error(path);
    assert!(is_refusal(&error, &prefix), "{error}");
}

fn second_batch_properties() -> WriterProperties {
    WriterProperties::builder()
        .set_dictionary_enabled(false)
        .set_encoding(Encoding::DELTA_LENGTH_BYTE_ARRAY)
        .set_writer_version(WriterVersion::PARQUET_2_0)
        .set_statistics_enabled(EnabledStatistics::None)
        .build()
}

#[test]
fn a_bad_value_after_a_batch_of_nulls_is_named_by_its_row() {
    let dir = tempfile::tempdir().unwrap();
    let mut text: Vec<Option<String>> = vec![None; 8192];
    text.extend((0..100).map(|row| Some(format!("x{}", row % 10))));
    text[8192 + 7] = Some("abQQ".to_owned());
    let batch = text_batch(StringArray::from(text));
    let swaps: [(&[u8], &[u8]); 1] = [(b"abQQ", b"ab\xe2\x82")];
    let path = common::write_file(
        dir.path(),
        "nulls_then_bad.parquet",
        patched(&batch, second_batch_properties(), &swaps),
    );
    assert_convert_refused(&path, "t");
    assert_place(&path, "t", "row 8200");
}

#[test]
fn a_bad_list_element_after_a_batch_of_shorter_lists_is_named_by_its_row() {
    let dir = tempfile::tempdir().unwrap();
    let mut builder = ListBuilder::new(StringBuilder::new());
    for _ in 0..8192 {
        builder.values().append_value("x");
        builder.append(true);
    }
    for row in 0..100 {
        builder
            .values()
            .append_value(if row == 50 { "abQQ" } else { "y" });
        builder.values().append_value("z");
        builder.append(true);
    }
    let batch =
        RecordBatch::try_from_iter([("t", Arc::new(builder.finish()) as ArrayRef)]).unwrap();
    let swaps: [(&[u8], &[u8]); 1] = [(b"abQQ", b"ab\xe2\x82")];
    let path = common::write_file(
        dir.path(),
        "lists_then_bad.parquet",
        patched(&batch, second_batch_properties(), &swaps),
    );
    assert_convert_refused(&path, "t");
    assert_place(&path, "t", "row 8243");
}

#[test]
fn values_starting_with_a_boundary_byte_name_the_row_in_every_position() {
    let dir = tempfile::tempdir().unwrap();
    for (e, encoding) in split_encodings().into_iter().enumerate() {
        for byte in [0x7fu8, 0x80, 0xbf, 0xc0, 0xc1, 0xfe, 0xff] {
            for (position, row) in [("first", 1), ("after_valid", 4), ("second_half", 3)] {
                let mut values = texts(None);
                match position {
                    "first" => values[0] = vec![byte, b'x'],
                    "after_valid" => values[3] = vec![byte, b'x'],
                    _ => {
                        values[2] = b"ab\xc2".to_vec();
                        values[3] = vec![byte, b'x'];
                    }
                }
                let path = flat(
                    dir.path(),
                    &format!("boundary_{e}_{byte:02x}_{position}.parquet"),
                    plain_v2(encoding, "name"),
                    values,
                );
                if byte == 0x7f && position != "second_half" {
                    assert_converts(&path);
                } else {
                    assert_refused(&path, "name");
                    assert_place(&path, "name", &format!("row {row}"));
                }
            }
        }
    }
}

fn csv_refusal(column: ArrayRef) -> IqlebError {
    let dir = tempfile::tempdir().unwrap();
    let batch = RecordBatch::try_from_iter([("at", column)]).unwrap();
    let bytes = parquet_bytes(&batch, None);
    convert_error(&common::write_file(
        dir.path(),
        "out_of_range.parquet",
        bytes,
    ))
}

#[test]
fn a_time_past_the_end_of_the_day_is_refused_rather_than_written() {
    let time = arrow::array::Time64MicrosecondArray::from(vec![90_000_000_000]);
    let error = csv_refusal(Arc::new(time));
    assert_eq!(error.kind(), "temporal-out-of-range", "{error}");
}

#[test]
fn a_millisecond_timestamp_too_large_for_microseconds_is_refused_with_its_value() {
    let at = arrow::array::TimestampMillisecondArray::from(vec![i64::MAX]);
    let error = csv_refusal(Arc::new(at));
    assert!(
        error.to_string().contains("Timestamp(Millisecond)"),
        "{error}"
    );
    assert!(error.to_string().contains(&i64::MAX.to_string()), "{error}");
}

#[test]
fn a_timestamp_too_large_for_microseconds_inside_a_struct_is_refused_rather_than_nulled() {
    let at = Arc::new(arrow::array::TimestampMillisecondArray::from(vec![
        i64::MAX,
    ]));
    let field = Arc::new(Field::new(
        "at",
        DataType::Timestamp(arrow::datatypes::TimeUnit::Millisecond, None),
        true,
    ));
    let record = arrow::array::StructArray::from(vec![(field, at as ArrayRef)]);
    let error = csv_refusal(Arc::new(record));
    assert_eq!(error.kind(), "value-out-of-range", "{error}");
}
