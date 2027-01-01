use super::*;
use std::io::Write;

fn union_type() -> arrow::datatypes::DataType {
    use arrow::datatypes::{DataType, Field, UnionFields, UnionMode};
    let fields = UnionFields::try_new(
        vec![0, 1],
        vec![
            Field::new("a", DataType::Int32, true),
            Field::new("b", DataType::Utf8, true),
        ],
    )
    .unwrap();
    DataType::Union(fields, UnionMode::Sparse)
}

#[test]
fn unions_are_refused_as_arrow_columns() {
    use arrow::datatypes::{DataType, Field, Fields};
    let union = union_type();
    let inner = Arc::new(Field::new("item", union.clone(), true));
    let entries = Field::new(
        "entries",
        DataType::Struct(Fields::from(vec![
            Field::new("keys", DataType::Utf8, false),
            Field::new("values", union.clone(), true),
        ])),
        false,
    );
    for datatype in [
        union.clone(),
        DataType::Struct(Fields::from(vec![Field::new("u", union.clone(), true)])),
        DataType::List(inner),
        DataType::Map(Arc::new(entries), false),
    ] {
        let field = Field::new("c", datatype, true);
        let err = plan_orc_field(&field).err().unwrap();
        assert_eq!(err.kind(), "unsupported-arrow-column");
    }
}

#[test]
fn other_plan_errors_pass_through() {
    use arrow::datatypes::{DataType, Field};
    let field = Field::new("c", DataType::Int32, true);
    assert!(plan_orc_field(&field).is_ok());
}

#[test]
fn batch_rows_shrinks_for_wide_text() {
    let rows = batch_rows(&[(9_000 * 10_240, 9_000)], MAX_BATCH_BYTES);
    assert!((1..=3_300).contains(&rows));
    assert!(rows * 10_240 <= MAX_BATCH_BYTES);
}

#[test]
fn batch_rows_keeps_the_default_for_narrow_text() {
    assert_eq!(
        batch_rows(&[(8 * 100_000, 100_000)], MAX_BATCH_BYTES),
        BATCH_SIZE
    );
}

#[test]
fn batch_rows_defaults_without_statistics() {
    assert_eq!(batch_rows(&[], MAX_BATCH_BYTES), BATCH_SIZE);
    assert_eq!(batch_rows(&[(0, 0)], MAX_BATCH_BYTES), BATCH_SIZE);
}

#[test]
fn batch_rows_uses_the_widest_stripe() {
    let spans = [(10 * 1_000, 1_000), (20_000 * 1_000, 1_000)];
    assert!(batch_rows(&spans, MAX_BATCH_BYTES) < 2_000);
}

#[test]
fn batch_rows_floors_at_one_row() {
    assert_eq!(batch_rows(&[(u64::MAX, 1)], MAX_BATCH_BYTES), 1);
}

#[test]
fn element_limit_errors_need_memory() {
    let error = ArrowError::ExternalError(
        "Out of spec, message: string/binary data length exceeds 67108864-element limit".into(),
    );
    assert!(matches!(
        read_error(Path::new("a.orc"), error),
        IqlebError::NeedsMemory { .. }
    ));
}

fn varint(value: u64) -> Vec<u8> {
    let mut out = Vec::new();
    let mut value = value;
    while value >= 0x80 {
        out.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
    out
}

#[test]
fn postscript_lengths_skip_unknown_fields() {
    let mut bytes = Vec::new();
    bytes.extend(varint(8));
    bytes.extend(varint(12));
    bytes.extend(varint(32));
    bytes.extend(varint(34));
    bytes.extend(varint(40));
    bytes.extend(varint(3));
    bytes.extend(varint(50));
    bytes.extend(varint(3));
    bytes.extend([1, 2, 3]);
    assert_eq!(postscript_lengths(&bytes), Ok((12, 0, 3)));
}

#[test]
fn postscript_lengths_reads_the_compression_field() {
    let mut bytes = Vec::new();
    bytes.extend(varint(8));
    bytes.extend(varint(12));
    bytes.extend(varint(16));
    bytes.extend(varint(1));
    bytes.extend(varint(40));
    bytes.extend(varint(3));
    assert_eq!(postscript_lengths(&bytes), Ok((12, 1, 3)));
}

#[test]
fn postscript_lengths_defaults_an_absent_metadata_length_to_zero() {
    let mut bytes = Vec::new();
    bytes.extend(varint(8));
    bytes.extend(varint(12));
    assert_eq!(postscript_lengths(&bytes), Ok((12, 0, 0)));

    let mut with_compression = Vec::new();
    with_compression.extend(varint(8));
    with_compression.extend(varint(12));
    with_compression.extend(varint(16));
    with_compression.extend(varint(1));
    assert_eq!(postscript_lengths(&with_compression), Ok((12, 1, 0)));
}

#[test]
fn postscript_varints_reject_u64_overflow() {
    let mut bytes = vec![0xff; 10];
    bytes[9] = 2;
    let mut offset = 0;
    assert!(read_varint(&bytes, &mut offset).is_err());
}

#[test]
fn guarded_file_rejects_oversized_chunks() {
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(b"ORC test").unwrap();
    let file_len = file.metadata().unwrap().len();
    let reader = GuardedFile::new(file, file_len, MAX_ORC_CHUNK_BYTES);
    assert!(reader.get_bytes(0, MAX_ORC_CHUNK_BYTES + 1).is_err());
    assert!(reader.get_bytes(file_len, 1).is_err());
}

fn assert_undecodable(error: &IqlebError) {
    assert!(matches!(error, IqlebError::InvalidData { .. }), "{error}");
    assert_eq!(
        error.to_string(),
        "'x.orc' isn't valid \u{2014} expected ORC file: the ORC reader could not decode this file; it is probably damaged"
    );
    let fields = error.fields();
    assert!(
        fields.contains(&("detailTag", "orc-undecodable".to_string())),
        "{fields:?}"
    );
    assert!(
        fields.iter().all(|(_, value)| !value.contains("boom-17")),
        "{fields:?}"
    );
}

#[test]
fn panic_guard_turns_decoder_panics_into_undecodable_errors() {
    let mut reader = PanicGuarded {
        inner: Some(std::iter::from_fn(
            || -> Option<Result<RecordBatch, IqlebError>> { panic!("boom-17") },
        )),
        path: PathBuf::from("x.orc"),
    };
    assert_undecodable(&reader.next().unwrap().unwrap_err());
    assert!(reader.next().is_none());
}

#[test]
fn guard_turns_a_panic_into_an_undecodable_error() {
    let error =
        guarded::<()>(Path::new("x.orc"), || panic!("assertion failed: boom-17")).unwrap_err();
    assert_undecodable(&error);
}

fn leaf_type(subtypes: Vec<u32>) -> proto::Type {
    proto::Type {
        kind: Some(proto::r#type::Kind::List as i32),
        subtypes,
        field_names: vec![],
        maximum_length: None,
        precision: None,
        scale: None,
        attributes: vec![],
    }
}

fn struct_root(subtypes: Vec<u32>) -> proto::Type {
    proto::Type {
        kind: Some(proto::r#type::Kind::Struct as i32),
        field_names: subtypes.iter().map(u32::to_string).collect(),
        ..leaf_type(subtypes)
    }
}

#[test]
fn validate_schema_tree_rejects_a_root_that_is_not_a_struct() {
    for (types, expected) in [
        (
            vec![],
            "'schema_tree.orc' isn't valid \u{2014} expected ORC file: the ORC reader could not decode this file; it is probably damaged",
        ),
        (
            vec![leaf_type(vec![])],
            "Failed while reading 'schema_tree.orc': Iqleb reads ORC files whose root type is a struct; this file's root is array",
        ),
    ] {
        let footer = proto::Footer {
            types,
            ..Default::default()
        };
        let err = schema_tree_of(&footer).expect_err("a non-struct root must be rejected");
        assert_eq!(err.to_string(), expected);
    }
}

fn schema_tree_of(footer: &proto::Footer) -> Result<bool, IqlebError> {
    let metadata = proto::Metadata::default();
    let mut metadata_bytes = Vec::new();
    metadata
        .encode(&mut metadata_bytes)
        .expect("encode Metadata");
    let mut footer_bytes = Vec::new();
    footer.encode(&mut footer_bytes).expect("encode Footer");

    let mut file_bytes = Vec::new();
    file_bytes.extend_from_slice(b"ORC");
    file_bytes.extend_from_slice(&metadata_bytes);
    file_bytes.extend_from_slice(&footer_bytes);
    let mut postscript = Vec::new();
    postscript.extend(varint(8));
    postscript.extend(varint(footer_bytes.len() as u64));
    postscript.extend(varint(40));
    postscript.extend(varint(metadata_bytes.len() as u64));
    file_bytes.extend_from_slice(&postscript);
    file_bytes.push(postscript.len() as u8);

    let mut file = tempfile::tempfile().unwrap();
    file.write_all(&file_bytes).unwrap();
    file.flush().unwrap();
    let tail = preflight(Path::new("schema_tree.orc"), &file).expect("valid tail");
    let budget = crate::read::guard::Budget::new(Path::new("schema_tree.orc"), u64::MAX);
    validate_schema_tree(Path::new("schema_tree.orc"), &file, &tail, &budget)
        .map(|(timestamps, _)| timestamps)
}

#[test]
fn decompress_footer_round_trips_a_zlib_block() {
    let payload = b"the quick brown fox jumps over the lazy dog".repeat(20);
    let mut compressed = Vec::new();
    {
        let mut encoder =
            flate2::write::DeflateEncoder::new(&mut compressed, flate2::Compression::default());
        encoder.write_all(&payload).unwrap();
        encoder.finish().unwrap();
    }
    let mut framed = Vec::new();
    let header = (compressed.len() as u32) << 1;
    framed.extend_from_slice(&header.to_le_bytes()[..3]);
    framed.extend_from_slice(&compressed);

    let out = decompress_footer(Path::new("z.orc"), &framed, 1, MAX_ORC_METADATA_BYTES)
        .expect("a well-formed block must decompress");
    assert_eq!(out, payload);
}

#[test]
fn decompress_footer_rejects_a_bomb_past_its_ceiling() {
    let payload = vec![0u8; 4 * 1024 * 1024];
    let mut compressed = Vec::new();
    {
        let mut encoder =
            flate2::write::DeflateEncoder::new(&mut compressed, flate2::Compression::best());
        encoder.write_all(&payload).unwrap();
        encoder.finish().unwrap();
    }
    let mut framed = Vec::new();
    let header = (compressed.len() as u32) << 1;
    framed.extend_from_slice(&header.to_le_bytes()[..3]);
    framed.extend_from_slice(&compressed);

    let err = decompress_footer(Path::new("bomb.orc"), &framed, 1, 1024)
        .expect_err("a block expanding past the ceiling must be rejected");
    assert!(matches!(err, IqlebError::InvalidData { .. }), "{err}");
}

#[test]
fn lzo_compressed_footers_are_refused() {
    let err = decompress_block(Path::new("lzo.orc"), &[0u8; 4], 3, MAX_ORC_METADATA_BYTES)
        .expect_err("LZO must be refused, not attempted");
    assert_eq!(err.kind(), "read-failed", "{err}");
    assert!(
        err.fields()
            .contains(&("detailTag", "orc-codec-unsupported".to_string())),
        "{:?}",
        err.fields()
    );
}

fn typed(kind: proto::r#type::Kind, subtypes: Vec<u32>, names: &[&str]) -> proto::Type {
    proto::Type {
        kind: Some(kind as i32),
        field_names: names.iter().map(|name| name.to_string()).collect(),
        ..leaf_type(subtypes)
    }
}

fn int_type() -> proto::Type {
    typed(proto::r#type::Kind::Int, vec![], &[])
}

fn chain_of_frames(frames: usize) -> proto::Footer {
    let mut types = vec![struct_root(vec![1])];
    for i in 1..frames - 1 {
        types.push(leaf_type(vec![(i + 1) as u32]));
    }
    types.push(int_type());
    proto::Footer {
        types,
        ..Default::default()
    }
}

#[test]
fn validate_schema_tree_accepts_a_chain_of_exactly_the_depth_limit() {
    let frames = MAX_NESTED_DEPTH as usize;
    assert!(schema_tree_of(&chain_of_frames(frames)).is_ok());
    for frames in [frames + 1, frames * 4, 300] {
        let err = schema_tree_of(&chain_of_frames(frames)).expect_err("a chain past the limit");
        assert!(matches!(err, IqlebError::SchemaTooDeep { .. }), "{err}");
    }
}

#[test]
fn validate_schema_tree_accepts_the_largest_union_and_a_map() {
    use proto::r#type::Kind;
    let variants: Vec<u32> = (2..129).collect();
    let mut types = vec![
        typed(Kind::Struct, vec![1, 129], &["u", "m"]),
        typed(Kind::Union, variants, &[]),
    ];
    types.extend((0..127).map(|_| int_type()));
    types.push(typed(Kind::Map, vec![130, 131], &[]));
    types.push(int_type());
    types.push(int_type());
    let footer = proto::Footer {
        types,
        ..Default::default()
    };
    assert!(schema_tree_of(&footer).is_ok());
}

fn assert_damaged_sentence(case: &str, error: &IqlebError) {
    assert_eq!(error.kind(), "invalid-data", "{case}: {error}");
    assert!(
        error
            .fields()
            .contains(&("detailTag", "orc-undecodable".to_string())),
        "{case}: {:?}",
        error.fields()
    );
    assert!(
        error.to_string().ends_with(
            "expected ORC file: the ORC reader could not decode this file; it is probably damaged"
        ),
        "{case}: {error}"
    );
}

#[test]
fn validate_schema_tree_refuses_each_malformed_shape_with_the_damaged_sentence() {
    use proto::r#type::Kind;
    let chain: Vec<proto::Type> = (1..=40u32)
        .map(|index| {
            if index == 40 {
                int_type()
            } else {
                leaf_type(vec![index + 1])
            }
        })
        .collect();
    let mut deep_then_damaged = vec![typed(Kind::Struct, vec![1, 41], &["a", "b"])];
    deep_then_damaged.extend(chain);
    deep_then_damaged.push(leaf_type(vec![]));
    let mut doubled_past_a_byte = vec![struct_root(vec![1])];
    doubled_past_a_byte.extend((1..254u32).map(|index| leaf_type(vec![index + 1])));
    doubled_past_a_byte.push(typed(Kind::Union, vec![255, 255], &[]));
    doubled_past_a_byte.push(int_type());
    let cases: Vec<(&str, Vec<proto::Type>)> = vec![
        ("child listed twice at the 256th level", doubled_past_a_byte),
        ("subtype past the list", vec![struct_root(vec![5])]),
        (
            "subtype equal to the list length",
            vec![struct_root(vec![1]), leaf_type(vec![2])],
        ),
        (
            "self reference",
            vec![struct_root(vec![1]), leaf_type(vec![1])],
        ),
        ("root self reference", vec![struct_root(vec![0])]),
        (
            "cycle through the root",
            vec![struct_root(vec![1]), leaf_type(vec![0])],
        ),
        (
            "earlier entry",
            vec![struct_root(vec![2]), int_type(), leaf_type(vec![1])],
        ),
        (
            "cycle",
            vec![struct_root(vec![1]), leaf_type(vec![2]), leaf_type(vec![1])],
        ),
        (
            "two parents",
            vec![
                struct_root(vec![1, 2]),
                leaf_type(vec![3]),
                leaf_type(vec![3]),
                int_type(),
            ],
        ),
        (
            "struct with fewer names than subtypes",
            vec![
                typed(Kind::Struct, vec![1, 2], &["a"]),
                int_type(),
                int_type(),
            ],
        ),
        (
            "struct with more names than subtypes",
            vec![typed(Kind::Struct, vec![1], &["a", "b"]), int_type()],
        ),
        (
            "root struct with names but no subtypes",
            vec![typed(Kind::Struct, vec![], &["a"])],
        ),
        (
            "list without a child",
            vec![struct_root(vec![1]), leaf_type(vec![])],
        ),
        (
            "list with two children",
            vec![
                struct_root(vec![1]),
                leaf_type(vec![2, 3]),
                int_type(),
                int_type(),
            ],
        ),
        (
            "map with one child",
            vec![
                struct_root(vec![1]),
                typed(Kind::Map, vec![2], &[]),
                int_type(),
            ],
        ),
        (
            "map with three children",
            vec![
                struct_root(vec![1]),
                typed(Kind::Map, vec![2, 3, 4], &[]),
                int_type(),
                int_type(),
                int_type(),
            ],
        ),
        ("union over 127 variants", {
            let mut types = vec![
                struct_root(vec![1]),
                typed(Kind::Union, (2..130).collect(), &[]),
            ];
            types.extend((0..128).map(|_| int_type()));
            types
        }),
        (
            "later child past the list",
            vec![typed(Kind::Struct, vec![1, 99], &["a", "b"]), int_type()],
        ),
        (
            "later child listed twice",
            vec![typed(Kind::Struct, vec![1, 1], &["a", "b"]), int_type()],
        ),
        (
            "later child that is the root",
            vec![typed(Kind::Struct, vec![1, 0], &["a", "b"]), int_type()],
        ),
        (
            "orphan type that refers to itself",
            vec![struct_root(vec![1]), int_type(), leaf_type(vec![2])],
        ),
        (
            "malformed type that no type refers to",
            vec![struct_root(vec![1]), int_type(), leaf_type(vec![])],
        ),
        (
            "shape defect after a path past the depth limit",
            deep_then_damaged,
        ),
    ];
    for (case, types) in cases {
        let footer = proto::Footer {
            types,
            ..Default::default()
        };
        let error = schema_tree_of(&footer).expect_err(case);
        assert_damaged_sentence(case, &error);
    }
}

#[test]
fn encrypted_columns_are_named_by_the_last_subtype_at_or_before_the_variant_root() {
    use proto::r#type::Kind;
    let footer = proto::Footer {
        types: vec![
            typed(Kind::Struct, vec![2, 1], &["b", "a"]),
            int_type(),
            int_type(),
        ],
        encryption: Some(proto::Encryption {
            variants: vec![proto::EncryptionVariant {
                root: Some(2),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let error = schema_tree_of(&footer).expect_err("an encrypted file is refused");
    assert_eq!(error.kind(), "document-refused", "{error}");
    assert!(error.to_string().contains("the columns 'a'"), "{error}");
}
