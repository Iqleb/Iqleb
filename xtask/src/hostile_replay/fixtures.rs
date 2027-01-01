const BYTE_ARRAY: i32 = 6;
const FIXED_LEN_BYTE_ARRAY: i32 = 7;
const INT64: i32 = 2;

type Field = (i16, u8, Vec<u8>);

pub(super) fn varint(mut value: u64, out: &mut Vec<u8>) {
    while value >= 0x80 {
        out.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn int(id: i16, kind: u8, value: i64) -> Field {
    let mut bytes = Vec::new();
    varint(((value << 1) ^ (value >> 63)) as u64, &mut bytes);
    (id, kind, bytes)
}

fn i32_field(id: i16, value: i32) -> Field {
    int(id, 5, i64::from(value))
}

fn i64_field(id: i16, value: i64) -> Field {
    int(id, 6, value)
}

fn text(id: i16, value: &str) -> Field {
    let mut bytes = Vec::new();
    varint(value.len() as u64, &mut bytes);
    bytes.extend_from_slice(value.as_bytes());
    (id, 8, bytes)
}

fn structure(fields: &[Field]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut last = 0i16;
    for (id, kind, bytes) in fields {
        out.push(((id - last) as u8) << 4 | kind);
        out.extend_from_slice(bytes);
        last = *id;
    }
    out.push(0);
    out
}

fn nested(id: i16, fields: &[Field]) -> Field {
    (id, 12, structure(fields))
}

fn list(id: i16, kind: u8, items: Vec<Vec<u8>>) -> Field {
    let mut bytes = vec![(items.len() as u8) << 4 | kind];
    items.into_iter().for_each(|item| bytes.extend(item));
    (id, 9, bytes)
}

fn levels(count: u64, value: u8) -> Vec<u8> {
    let mut run = Vec::new();
    varint(count << 1, &mut run);
    run.push(value);
    let mut out = (run.len() as u32).to_le_bytes().to_vec();
    out.extend(run);
    out
}

fn element(
    physical: Option<i32>,
    length: Option<i32>,
    repetition: Option<i32>,
    name: &str,
    children: Option<i32>,
) -> Vec<u8> {
    let mut fields = Vec::new();
    for (id, value) in [(1, physical), (2, length), (3, repetition)] {
        fields.extend(value.map(|value| i32_field(id, value)));
    }
    fields.push(text(4, name));
    fields.extend(children.map(|children| i32_field(5, children)));
    structure(&fields)
}

fn page(kind: i32, header: Field, body: &[u8]) -> Vec<u8> {
    let size = body.len() as i32;
    let mut out = structure(&[
        i32_field(1, kind),
        i32_field(2, size),
        i32_field(3, size),
        header,
    ]);
    out.extend_from_slice(body);
    out
}

struct Chunk {
    schema: Vec<Vec<u8>>,
    path: Vec<&'static str>,
    physical: i32,
    codec: i32,
    dictionary: Option<Vec<u8>>,
    data: Vec<u8>,
    values: i64,
    rows: i64,
}

fn parquet(chunk: Chunk) -> Vec<u8> {
    let mut file = b"PAR1".to_vec();
    let first = file.len() as i64;
    let dictionary_len = chunk.dictionary.as_ref().map_or(0, Vec::len) as i64;
    file.extend(chunk.dictionary.iter().flatten());
    file.extend_from_slice(&chunk.data);
    let total = dictionary_len + chunk.data.len() as i64;
    let names = chunk.path.iter().map(|name| text(8, name).2).collect();
    let mut meta = vec![
        i32_field(1, chunk.physical),
        list(2, 5, vec![vec![0]]),
        list(3, 8, names),
        i32_field(4, chunk.codec),
        i64_field(5, chunk.values),
        i64_field(6, total),
        i64_field(7, total),
        i64_field(9, first + dictionary_len),
    ];
    if chunk.dictionary.is_some() {
        meta.push(i64_field(11, first));
    }
    let column = structure(&[i64_field(2, first), nested(3, &meta)]);
    let group = structure(&[
        list(1, 12, vec![column]),
        i64_field(2, total),
        i64_field(3, chunk.rows),
    ]);
    let footer = structure(&[
        i32_field(1, 1),
        list(2, 12, chunk.schema),
        i64_field(3, chunk.rows),
        list(4, 12, vec![group]),
    ]);
    file.extend_from_slice(&footer);
    file.extend_from_slice(&(footer.len() as u32).to_le_bytes());
    file.extend_from_slice(b"PAR1");
    file
}

fn data_header(values: i32, encoding: i32, level_encoding: i32) -> Vec<Field> {
    vec![
        i32_field(1, values),
        i32_field(2, encoding),
        i32_field(3, level_encoding),
        i32_field(4, level_encoding),
    ]
}

fn data_page(values: i32, encoding: i32, body: &[u8]) -> Vec<u8> {
    page(0, nested(5, &data_header(values, encoding, 3)), body)
}

fn one_column(column: Vec<u8>, physical: i32, data: Vec<u8>, rows: i64) -> Chunk {
    Chunk {
        schema: vec![element(None, None, None, "schema", Some(1)), column],
        path: vec!["a"],
        physical,
        codec: 0,
        dictionary: None,
        data,
        values: rows,
        rows,
    }
}

fn text_column(data: Vec<u8>, rows: i64) -> Chunk {
    let column = element(Some(BYTE_ARRAY), None, Some(0), "a", None);
    one_column(column, BYTE_ARRAY, data, rows)
}

fn plain_words() -> Vec<u8> {
    let mut body = Vec::new();
    for word in ["a", "bb", "ccc"] {
        body.extend_from_slice(&(word.len() as u32).to_le_bytes());
        body.extend_from_slice(word.as_bytes());
    }
    body
}

pub(super) fn parquet_fixed_length(type_length: i32) -> Vec<u8> {
    let physical = FIXED_LEN_BYTE_ARRAY;
    let column = element(Some(physical), Some(type_length), Some(0), "a", None);
    let data = data_page(50, 0, &[0u8; 200]);
    parquet(one_column(column, physical, data, 50))
}

pub(super) fn parquet_list(values: u64) -> Vec<u8> {
    let mut body = levels(values, 1);
    body.extend(levels(values, 3));
    body.push(2);
    varint(values << 1, &mut body);
    body.push(0);
    let entries: Vec<u8> = [1i64, 2, 3].iter().flat_map(|v| v.to_le_bytes()).collect();
    let dictionary = page(2, nested(7, &[i32_field(1, 3), i32_field(2, 2)]), &entries);
    parquet(Chunk {
        schema: vec![
            element(None, None, None, "schema", Some(1)),
            element(None, None, Some(1), "a", Some(1)),
            element(None, None, Some(2), "list", Some(1)),
            element(Some(INT64), None, Some(1), "element", None),
        ],
        path: vec!["a", "list", "element"],
        physical: INT64,
        codec: 0,
        dictionary: Some(dictionary),
        data: data_page(values as i32, 8, &body),
        values: values as i64,
        rows: 10,
    })
}

pub(super) fn parquet_plain_text() -> Vec<u8> {
    parquet(text_column(data_page(3, 0, &plain_words()), 3))
}

pub(super) fn parquet_level_encoding(encoding: i32) -> Vec<u8> {
    let mut body = levels(3, 1);
    body.extend([1i64, 2, 3].iter().flat_map(|value| value.to_le_bytes()));
    let column = element(Some(INT64), None, Some(1), "a", None);
    let data = page(0, nested(5, &data_header(3, 0, encoding)), &body);
    parquet(one_column(column, INT64, data, 3))
}

pub(super) fn parquet_dictionary(entries: i32, uncompressed: i32, body_bytes: usize) -> Vec<u8> {
    let body = vec![0u8; body_bytes];
    let mut indices = vec![1u8];
    varint(8 << 1, &mut indices);
    indices.push(0);
    let header = nested(7, &[i32_field(1, entries), i32_field(2, 0)]);
    let mut dictionary = structure(&[
        i32_field(1, 2),
        i32_field(2, uncompressed),
        i32_field(3, body_bytes as i32),
        header,
    ]);
    dictionary.extend_from_slice(&body);
    parquet(Chunk {
        codec: 1,
        dictionary: Some(dictionary),
        ..text_column(data_page(8, 8, &indices), 8)
    })
}

fn avro_long(out: &mut Vec<u8>, value: u64) {
    varint(value << 1, out);
}

fn avro_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    avro_long(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

fn avro_container(schema: &str, codec: &[u8], rows: u64, payload: &[u8]) -> Vec<u8> {
    let sync = [0xa5; 16];
    let mut bytes = b"Obj\x01".to_vec();
    avro_long(&mut bytes, 2);
    avro_bytes(&mut bytes, b"avro.schema");
    avro_bytes(&mut bytes, schema.as_bytes());
    avro_bytes(&mut bytes, b"avro.codec");
    avro_bytes(&mut bytes, codec);
    avro_long(&mut bytes, 0);
    bytes.extend(sync);
    avro_long(&mut bytes, rows);
    avro_long(&mut bytes, payload.len() as u64);
    bytes.extend_from_slice(payload);
    bytes.extend(sync);
    bytes
}

const AVRO_BYTES_ROW: &str =
    r#"{"type":"record","name":"Row","fields":[{"name":"v","type":"bytes"}]}"#;

pub(super) fn avro_nested_counts(rows: u64, outer: u64, inner: u64) -> Vec<u8> {
    avro_nested_items(
        r#"{"type":"array","items":"null"}"#,
        &[],
        rows,
        outer,
        inner,
    )
}

pub(super) fn avro_nested_items(
    collection: &str,
    item: &[u8],
    rows: u64,
    outer: u64,
    inner: u64,
) -> Vec<u8> {
    let schema = format!(
        r#"{{"type":"record","name":"Row","fields":[{{"name":"v","type":{{"type":"array","items":{collection}}}}}]}}"#
    );
    let mut row = Vec::new();
    avro_long(&mut row, outer);
    for _ in 0..outer {
        avro_long(&mut row, inner);
        row.extend(item.repeat(inner as usize));
        avro_long(&mut row, 0);
    }
    avro_long(&mut row, 0);
    avro_container(&schema, b"null", rows, &row.repeat(rows as usize))
}

pub(super) fn avro_snappy_declared_length(inflated: u32) -> Vec<u8> {
    let mut payload = Vec::new();
    varint(u64::from(inflated), &mut payload);
    payload.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    avro_container(AVRO_BYTES_ROW, b"snappy", 1, &payload)
}

pub(super) fn avro_oversized_value_after(rows: u64, value_bytes: u64) -> Vec<u8> {
    let mut payload = vec![0u8; rows as usize];
    avro_long(&mut payload, value_bytes);
    avro_container(AVRO_BYTES_ROW, b"null", rows + 1, &payload)
}

pub(super) fn deep_json(depth: usize, lines: bool) -> Vec<u8> {
    let record = format!("{{\"a\":{}1{}}}", "[".repeat(depth), "]".repeat(depth));
    if lines {
        format!("{record}\n").into_bytes()
    } else {
        format!("[{record}]").into_bytes()
    }
}

pub(super) fn nested_arrays(depth: usize) -> Vec<u8> {
    format!("{}{}", "[".repeat(depth), "]".repeat(depth)).into_bytes()
}

pub(super) fn csv_long_quoted_field(bytes: usize) -> Vec<u8> {
    let mut out = b"a,b\n1,\"".to_vec();
    out.resize(out.len() + bytes, b'x');
    out
}

pub(super) fn csv_many_columns(columns: usize) -> Vec<u8> {
    let header: Vec<String> = (0..columns).map(|n| format!("c{n}")).collect();
    let row = vec!["1"; columns];
    format!("{}\n{}\n", header.join(","), row.join(",")).into_bytes()
}

pub(super) fn csv_wide_names(columns: usize, name_bytes: usize) -> Vec<u8> {
    let name = "n".repeat(name_bytes);
    let header: Vec<String> = (0..columns).map(|n| format!("{name}{n}")).collect();
    format!("{}\n", header.join(",")).into_bytes()
}

pub(super) fn csv_long_line(bytes: usize) -> Vec<u8> {
    let mut out = b"a,b\n1,".to_vec();
    out.resize(out.len() + bytes, b'x');
    out.push(b'\n');
    out
}

fn json_repeated_key(keys: usize) -> String {
    let members: Vec<String> = (0..keys).map(|n| format!("\"{n}\":1")).collect();
    format!("{{{},\"0\":1}}", members.join(","))
}

pub(super) fn json_wrapper_repeated_key(keys: usize) -> Vec<u8> {
    json_repeated_key(keys).into_bytes()
}

pub(super) fn json_record_repeated_key(keys: usize) -> Vec<u8> {
    format!("[{}]", json_repeated_key(keys)).into_bytes()
}

pub(super) fn json_nested_repeated_key(keys: usize) -> Vec<u8> {
    format!("[{{\"a\":{}}}]", json_repeated_key(keys)).into_bytes()
}

pub(super) fn nested_objects(depth: usize) -> Vec<u8> {
    let inner = (0..depth).fold(String::from("1"), |inner, _| format!("{{\"k\":{inner}}}"));
    format!("[{{\"id\":1,\"a\":{inner}}}]").into_bytes()
}

fn json_text_record(bytes: usize) -> Vec<u8> {
    let mut out = b"{\"a\":\"".to_vec();
    out.resize(out.len() + bytes, b'x');
    out.extend_from_slice(b"\"}");
    out
}

pub(super) fn json_records(count: usize, bytes: usize, lines: bool) -> Vec<u8> {
    let record = json_text_record(bytes);
    let mut out = Vec::with_capacity((record.len() + 1) * count + 2);
    if !lines {
        out.push(b'[');
    }
    for index in 0..count {
        out.extend_from_slice(&record);
        if lines {
            out.push(b'\n');
        } else if index + 1 < count {
            out.push(b',');
        }
    }
    if !lines {
        out.push(b']');
    }
    out
}

pub(super) fn json_wide_keys(fields: usize, name_bytes: usize) -> Vec<u8> {
    let members: Vec<String> = (0..fields)
        .map(|index| format!("\"{index:0>name_bytes$}\":1"))
        .collect();
    format!("[{{{}}}]", members.join(",")).into_bytes()
}

pub(super) fn parquet_zstd_page(uncompressed: i32, compressed: usize) -> Vec<u8> {
    let mut data = structure(&[
        i32_field(1, 0),
        i32_field(2, uncompressed),
        i32_field(3, compressed as i32),
        nested(5, &data_header(3, 5, 3)),
    ]);
    data.resize(data.len() + compressed, 0);
    parquet(Chunk {
        codec: 6,
        ..text_column(data, 3)
    })
}

pub(super) fn parquet_wide_header(statistics_bytes: usize) -> Vec<u8> {
    let mut header = data_header(3, 0, 3);
    header.push(nested(5, &[text(5, &"x".repeat(statistics_bytes))]));
    let data = page(0, nested(5, &header), &plain_words());
    parquet(text_column(data, 3))
}

pub(super) fn jsonl_mixed_records(count: usize, bytes: usize) -> Vec<u8> {
    let mut out = b"{\"a\":{\"k\":1}}\n{\"a\":\"x\"}\n".to_vec();
    out.extend(json_records(count, bytes, true));
    out
}
