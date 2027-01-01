use super::fixtures::varint;

fn field(id: u64, value: u64, out: &mut Vec<u8>) {
    varint(id << 3, out);
    varint(value, out);
}

pub(super) fn orc(footer_len: Option<u64>, metadata_len: u64) -> Vec<u8> {
    let mut footer = Vec::new();
    field(1, 3, &mut footer);
    field(2, 3, &mut footer);
    footer.extend([0x22, 0x02, 0x08, 0x0c]);
    field(6, 0, &mut footer);
    orc_with_footer(0, footer, footer_len, metadata_len)
}

pub(super) fn orc_empty_stripes(count: usize) -> Vec<u8> {
    orc_with_footer(0, [0x1a, 0].repeat(count), None, 0)
}

pub(super) fn orc_types(count: usize) -> Vec<u8> {
    orc_with_footer(0, [0x22, 0].repeat(count), None, 0)
}

pub(super) fn orc_stripe(data_len: usize) -> Vec<u8> {
    let mut stripe = Vec::new();
    for (id, value) in [(1, 3), (2, 0), (3, data_len as u64), (4, 0), (5, 3)] {
        field(id, value, &mut stripe);
    }
    let mut footer = Vec::new();
    field(1, 3, &mut footer);
    field(2, 3 + data_len as u64, &mut footer);
    footer.extend([0x1a, stripe.len() as u8]);
    footer.extend(stripe);
    footer.extend(b"\x22\x07\x08\x0c\x10\x01\x1a\x01a\x22\x02\x08\x04");
    field(6, 3, &mut footer);
    orc_with_footer(data_len, footer, None, 0)
}

fn orc_with_footer(
    data_len: usize,
    footer: Vec<u8>,
    footer_len: Option<u64>,
    metadata_len: u64,
) -> Vec<u8> {
    let mut postscript = Vec::new();
    field(
        1,
        footer_len.unwrap_or(footer.len() as u64),
        &mut postscript,
    );
    field(2, 0, &mut postscript);
    field(5, metadata_len, &mut postscript);
    varint(8000 << 3 | 2, &mut postscript);
    postscript.extend([3, b'O', b'R', b'C']);
    let mut out = b"ORC".to_vec();
    out.resize(3 + data_len, 0);
    out.extend(footer);
    let length = postscript.len() as u8;
    out.extend(postscript);
    out.push(length);
    out
}

pub(super) fn arrow_footer_lie(declared: i32) -> Vec<u8> {
    let mut out = b"ARROW1\0\0".to_vec();
    out.extend([0u8; 64]);
    out.extend(declared.to_le_bytes());
    out.extend_from_slice(b"ARROW1");
    out
}

#[derive(Clone)]
enum Value {
    Byte(u8),
    Int(i64),
    Text(&'static str),
    Words(usize, Vec<i64>),
    Table(Table),
    Tables(Vec<Table>),
}

type Table = Vec<(usize, Value)>;

fn align(out: &mut Vec<u8>, ahead: usize) {
    while !(out.len() + ahead).is_multiple_of(8) {
        out.push(0);
    }
}

fn link(out: &mut [u8], at: usize, target: usize) {
    out[at..at + 4].copy_from_slice(&((target - at) as u32).to_le_bytes());
}

fn write_table(table: &Table, out: &mut Vec<u8>) -> usize {
    let slots = table.iter().map(|(slot, _)| slot + 1).max().unwrap_or(0);
    let vtable_len = 4 + 2 * slots;
    align(out, vtable_len);
    let vtable = out.len();
    out.resize(vtable + vtable_len, 0);
    let start = out.len();
    let size = 8 + 8 * table.len();
    out.resize(start + size, 0);
    let mut put = |at: usize, value: u16| out[at..at + 2].copy_from_slice(&value.to_le_bytes());
    put(vtable, vtable_len as u16);
    put(vtable + 2, size as u16);
    put(start, vtable_len as u16);
    for (index, (slot, _)) in table.iter().enumerate() {
        put(vtable + 4 + 2 * slot, 8 + 8 * index as u16);
    }
    for (index, (_, value)) in table.iter().enumerate() {
        let at = start + 8 + 8 * index;
        match value {
            Value::Byte(byte) => out[at] = *byte,
            Value::Int(int) => out[at..at + 8].copy_from_slice(&int.to_le_bytes()),
            Value::Text(text) => {
                align(out, 4);
                link_here(out, at);
                out.extend((text.len() as u32).to_le_bytes());
                out.extend(text.bytes());
                out.push(0);
            }
            Value::Words(count, words) => {
                align(out, 4);
                link_here(out, at);
                out.extend((*count as u32).to_le_bytes());
                out.extend(words.iter().flat_map(|word| word.to_le_bytes()));
            }
            Value::Table(child) => {
                let child = write_table(child, out);
                link(out, at, child);
            }
            Value::Tables(children) => {
                align(out, 4);
                link_here(out, at);
                out.extend((children.len() as u32).to_le_bytes());
                let first = out.len();
                out.resize(first + 4 * children.len(), 0);
                for (index, child) in children.iter().enumerate() {
                    let child = write_table(child, out);
                    link(out, first + 4 * index, child);
                }
            }
        }
    }
    start
}

fn link_here(out: &mut [u8], at: usize) {
    link(out, at, out.len());
}

fn flatbuffer(root: &Table) -> Vec<u8> {
    let mut out = vec![0; 4];
    let start = write_table(root, &mut out);
    link(&mut out, 0, start);
    align(&mut out, 0);
    out
}

const SCHEMA: u8 = 1;
const DICTIONARY_BATCH: u8 = 2;
const RECORD_BATCH: u8 = 3;
const INT: u8 = 2;
const FIXED_SIZE_BINARY: u8 = 15;

fn arrow_message(kind: u8, header: &Table, body: &[u8], out: &mut Vec<u8>) -> Vec<i64> {
    let message = flatbuffer(&vec![
        (0, Value::Byte(4)),
        (1, Value::Byte(kind)),
        (2, Value::Table(header.clone())),
        (3, Value::Int(body.len() as i64)),
    ]);
    let block = vec![
        out.len() as i64,
        8 + message.len() as i64,
        body.len() as i64,
    ];
    out.extend([0xff; 4]);
    out.extend((message.len() as i32).to_le_bytes());
    out.extend(message);
    out.extend(body);
    block
}

fn arrow_file(field: Table, messages: &[(u8, Table, Vec<u8>)]) -> Vec<u8> {
    let schema = vec![(1, Value::Tables(vec![field]))];
    let mut out = b"ARROW1\0\0".to_vec();
    arrow_message(SCHEMA, &schema, &[], &mut out);
    let mut blocks = [Vec::new(), Vec::new()];
    for (kind, header, body) in messages {
        let block = arrow_message(*kind, header, body, &mut out);
        blocks[usize::from(*kind == RECORD_BATCH)].extend(block);
    }
    out.extend([0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0]);
    let [dictionaries, batches] = blocks;
    let footer = flatbuffer(&vec![
        (0, Value::Byte(4)),
        (1, Value::Table(schema)),
        (2, Value::Words(dictionaries.len() / 3, dictionaries)),
        (3, Value::Words(batches.len() / 3, batches)),
    ]);
    out.extend(&footer);
    out.extend((footer.len() as i32).to_le_bytes());
    out.extend_from_slice(b"ARROW1");
    out
}

fn arrow_batch(rows: i64, buffers: Vec<i64>) -> Table {
    vec![
        (0, Value::Int(rows)),
        (1, Value::Words(1, vec![rows, 0])),
        (2, Value::Words(buffers.len() / 2, buffers)),
    ]
}

fn integer(bits: i64) -> Table {
    vec![(0, Value::Int(bits)), (1, Value::Byte(1))]
}

pub(super) fn arrow_compressed(declared: i64) -> Vec<u8> {
    let field = vec![
        (0, Value::Text("a")),
        (2, Value::Byte(INT)),
        (3, Value::Table(integer(64))),
        (5, Value::Tables(vec![])),
    ];
    let mut batch = arrow_batch(1, vec![0, 0, 0, 16]);
    batch.push((3, Value::Table(vec![(0, Value::Byte(1))])));
    let mut body = declared.to_le_bytes().to_vec();
    body.extend([0; 8]);
    arrow_file(field, &[(RECORD_BATCH, batch, body)])
}

pub(super) fn arrow_delta(entries: i64) -> Vec<u8> {
    let field = vec![
        (0, Value::Text("a")),
        (1, Value::Byte(1)),
        (2, Value::Byte(FIXED_SIZE_BINARY)),
        (3, Value::Table(vec![(0, Value::Int(0))])),
        (
            4,
            Value::Table(vec![(0, Value::Int(0)), (1, Value::Table(integer(32)))]),
        ),
        (5, Value::Tables(vec![])),
    ];
    let dictionary = |is_delta| {
        let values = arrow_batch(entries, vec![0; 4]);
        let header = vec![
            (0, Value::Int(0)),
            (1, Value::Table(values)),
            (2, Value::Byte(is_delta)),
        ];
        (DICTIONARY_BATCH, header, vec![])
    };
    let rows = (RECORD_BATCH, arrow_batch(1, vec![0, 0, 0, 4]), vec![0; 8]);
    arrow_file(field, &[dictionary(0), dictionary(1), rows])
}

const SQLITE_PAGE: usize = 512;

fn sqlite_varint(value: u64) -> Vec<u8> {
    let mut out = vec![(value & 0x7f) as u8];
    let mut rest = value >> 7;
    while rest > 0 {
        out.insert(0, (rest & 0x7f) as u8 | 0x80);
        rest >>= 7;
    }
    out
}

fn sqlite_leaf(page: &mut [u8], header: usize, cell: &[u8]) {
    let start = page.len() - cell.len();
    page[start..].copy_from_slice(cell);
    page[header] = 0x0d;
    page[header + 4] = 1;
    page[header + 5..header + 7].copy_from_slice(&(start as u16).to_be_bytes());
    page[header + 8..header + 10].copy_from_slice(&(start as u16).to_be_bytes());
}

pub(super) fn sqlite_blob_declaring(bytes: u64) -> Vec<u8> {
    let mut file = vec![0; 2 * SQLITE_PAGE];
    let (first, second) = file.split_at_mut(SQLITE_PAGE);
    first[..16].copy_from_slice(b"SQLite format 3\0");
    first[16..24].copy_from_slice(&[2, 0, 1, 1, 0, 64, 32, 32]);
    for (at, value) in [(24, 1u32), (28, 2), (40, 1), (44, 4), (56, 1), (92, 1)] {
        first[at..at + 4].copy_from_slice(&value.to_be_bytes());
    }
    let sql = b"CREATE TABLE t(v BLOB)";
    let mut record = vec![6, 23, 15, 15, 1, 13 + 2 * sql.len() as u8];
    record.extend_from_slice(b"tablett\x02");
    record.extend_from_slice(sql);
    let mut schema = vec![record.len() as u8, 1];
    schema.extend(record);
    sqlite_leaf(first, 100, &schema);
    let serial = sqlite_varint(12 + 2 * bytes);
    let payload = 1 + serial.len() as u64 + bytes;
    let spilled = 39 + payload.saturating_sub(39) % (SQLITE_PAGE as u64 - 4);
    let local = match payload {
        0..=477 => payload,
        _ if spilled <= 477 => spilled,
        _ => 39,
    };
    let mut cell = sqlite_varint(payload);
    cell.push(1);
    let start = cell.len();
    cell.push(1 + serial.len() as u8);
    cell.extend(serial);
    cell.resize(start + local as usize, 0);
    if local < payload {
        cell.extend(3u32.to_be_bytes());
    }
    sqlite_leaf(second, 0, &cell);
    file
}
