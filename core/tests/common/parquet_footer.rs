use super::options::options_for;
use arrow::array::RecordBatch;
use iqleb_core::{IqlebError, OutputFormat};
use parquet::arrow::ArrowWriter;
use parquet::file::metadata::{ParquetMetaData, ParquetMetaDataReader, ParquetMetaDataWriter};
use parquet::file::properties::WriterProperties;
use parquet::file::statistics::Statistics;
use std::ops::Range;
use std::path::Path;

pub fn parquet_bytes(batch: &RecordBatch, properties: Option<WriterProperties>) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut writer = ArrowWriter::try_new(&mut bytes, batch.schema(), properties).unwrap();
    writer.write(batch).unwrap();
    writer.close().unwrap();
    bytes
}

pub fn footer_range(bytes: &[u8]) -> Range<usize> {
    let tail = bytes.len() - 8;
    let footer = u32::from_le_bytes(bytes[tail..tail + 4].try_into().unwrap()) as usize;
    tail - footer..tail
}

pub fn reframed(bytes: &[u8], edit: impl FnOnce(ParquetMetaData) -> ParquetMetaData) -> Vec<u8> {
    let footer = footer_range(bytes);
    let metadata = ParquetMetaDataReader::decode_metadata(&bytes[footer.clone()]).unwrap();
    let mut out = bytes[..footer.start].to_vec();
    ParquetMetaDataWriter::new(&mut out, &edit(metadata))
        .finish()
        .unwrap();
    out
}

pub fn rewrite_statistics(path: &Path, stats: impl Fn(usize, usize) -> Option<Statistics>) {
    let edited = reframed(&std::fs::read(path).unwrap(), |metadata| {
        let groups = metadata
            .row_groups()
            .iter()
            .enumerate()
            .map(|(row_group, group)| {
                let columns = group
                    .columns()
                    .iter()
                    .enumerate()
                    .map(|(index, column)| match stats(row_group, index) {
                        Some(stats) => {
                            let builder = column.clone().into_builder().set_statistics(stats);
                            builder.build().unwrap()
                        }
                        None => column.clone(),
                    })
                    .collect();
                let builder = group.clone().into_builder().set_column_metadata(columns);
                builder.build().unwrap()
            })
            .collect();
        metadata.into_builder().set_row_groups(groups).build()
    });
    std::fs::write(path, edited).unwrap();
}

pub fn csv_of(bytes: &[u8]) -> Result<String, IqlebError> {
    let dir = tempfile::tempdir().unwrap();
    let input = super::write_file(dir.path(), "in.parquet", bytes);
    let output = dir.path().join("out.csv");
    let options = options_for(OutputFormat::Csv);
    iqleb_core::convert(&input, &output, &options, |_| {})?;
    Ok(std::fs::read_to_string(&output).unwrap())
}

pub fn refusal_of(bytes: &[u8]) -> String {
    csv_of(bytes).expect_err("refused").to_string()
}

pub fn with_file_rows(bytes: &[u8], from: u8, to: u8) -> Vec<u8> {
    let footer = footer_range(bytes);
    let field = bytes[footer.clone()]
        .windows(2)
        .position(|pair| pair == [0x16, from * 2])
        .unwrap();
    let mut out = bytes.to_vec();
    out[footer.start + field + 1] = to * 2;
    out
}

#[derive(Clone, Debug)]
pub enum Thrift {
    Bool(bool),
    Byte(u8),
    I16(i16),
    I32(i32),
    I64(i64),
    Double(Vec<u8>),
    Binary(Vec<u8>),
    Struct(Vec<(i16, Thrift)>),
    List(u8, Vec<Thrift>),
}

impl Thrift {
    fn code(&self) -> u8 {
        match self {
            Thrift::Bool(true) => 1,
            Thrift::Bool(false) => 2,
            Thrift::Byte(_) => 3,
            Thrift::I16(_) => 4,
            Thrift::I32(_) => 5,
            Thrift::I64(_) => 6,
            Thrift::Double(_) => 7,
            Thrift::Binary(_) => 8,
            Thrift::List(..) => 9,
            Thrift::Struct(_) => 12,
        }
    }

    pub fn field(&mut self, id: i16) -> &mut Thrift {
        match self {
            Thrift::Struct(fields) => &mut fields.iter_mut().find(|(i, _)| *i == id).unwrap().1,
            other => panic!("not a struct: {other:?}"),
        }
    }

    pub fn int(&self) -> i64 {
        match self {
            Thrift::I16(v) => i64::from(*v),
            Thrift::I32(v) => i64::from(*v),
            Thrift::I64(v) => *v,
            other => panic!("not an integer: {other:?}"),
        }
    }

    pub fn item(&mut self, index: usize) -> &mut Thrift {
        match self {
            Thrift::List(_, items) => &mut items[index],
            other => panic!("not a list: {other:?}"),
        }
    }

    pub fn set(&mut self, id: i16, value: Thrift) {
        let Thrift::Struct(fields) = self else {
            panic!("not a struct")
        };
        fields.retain(|(i, _)| *i != id);
        let at = fields
            .iter()
            .position(|(i, _)| *i > id)
            .unwrap_or(fields.len());
        fields.insert(at, (id, value));
    }
}

fn varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value & 0x7F) as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn zigzag(out: &mut Vec<u8>, value: i64) {
    varint(out, ((value << 1) ^ (value >> 63)) as u64);
}

fn encode_value(out: &mut Vec<u8>, value: &Thrift) {
    match value {
        Thrift::Bool(_) => {}
        Thrift::Byte(v) => out.push(*v),
        Thrift::I16(v) => zigzag(out, i64::from(*v)),
        Thrift::I32(v) => zigzag(out, i64::from(*v)),
        Thrift::I64(v) => zigzag(out, *v),
        Thrift::Double(bytes) => out.extend_from_slice(bytes),
        Thrift::Binary(bytes) => {
            varint(out, bytes.len() as u64);
            out.extend_from_slice(bytes);
        }
        Thrift::List(code, items) => {
            if items.len() < 15 {
                out.push((items.len() as u8) << 4 | code);
            } else {
                out.push(0xF0 | code);
                varint(out, items.len() as u64);
            }
            for item in items {
                match item {
                    Thrift::Bool(flag) => out.push(if *flag { 1 } else { 2 }),
                    other => encode_value(out, other),
                }
            }
        }
        Thrift::Struct(fields) => {
            let mut last = 0;
            for (id, field) in fields {
                if (1..=15).contains(&(id - last)) {
                    out.push(((id - last) as u8) << 4 | field.code());
                } else {
                    out.push(field.code());
                    zigzag(out, i64::from(*id));
                }
                last = *id;
                encode_value(out, field);
            }
            out.push(0);
        }
    }
}

struct Cursor<'a>(&'a [u8]);

impl Cursor<'_> {
    fn byte(&mut self) -> u8 {
        let byte = self.0[0];
        self.0 = &self.0[1..];
        byte
    }

    fn varint(&mut self) -> u64 {
        let mut value = 0;
        let mut shift = 0;
        loop {
            let byte = self.byte();
            value |= u64::from(byte & 0x7F) << shift;
            if byte & 0x80 == 0 {
                return value;
            }
            shift += 7;
        }
    }

    fn zigzag(&mut self) -> i64 {
        let value = self.varint();
        (value >> 1) as i64 ^ -((value & 1) as i64)
    }

    fn take(&mut self, len: usize) -> Vec<u8> {
        let (head, tail) = self.0.split_at(len);
        self.0 = tail;
        head.to_vec()
    }

    fn value(&mut self, code: u8) -> Thrift {
        match code {
            1 => Thrift::Bool(true),
            2 => Thrift::Bool(false),
            3 => Thrift::Byte(self.byte()),
            4 => Thrift::I16(self.zigzag() as i16),
            5 => Thrift::I32(self.zigzag() as i32),
            6 => Thrift::I64(self.zigzag()),
            7 => Thrift::Double(self.take(8)),
            8 => {
                let len = self.varint() as usize;
                Thrift::Binary(self.take(len))
            }
            9 => {
                let header = self.byte();
                let code = header & 0x0F;
                let len = match header >> 4 {
                    15 => self.varint() as usize,
                    short => short as usize,
                };
                Thrift::List(code, (0..len).map(|_| self.value(code)).collect())
            }
            12 => {
                let mut fields = Vec::new();
                let mut last = 0i16;
                loop {
                    let header = self.byte();
                    if header == 0 {
                        return Thrift::Struct(fields);
                    }
                    last = match header >> 4 {
                        0 => self.zigzag() as i16,
                        delta => last + i16::from(delta),
                    };
                    fields.push((last, self.value(header & 0x0F)));
                }
            }
            other => panic!("thrift type {other}"),
        }
    }
}

pub fn refooted(bytes: &[u8], edit: impl FnOnce(&mut Thrift)) -> Vec<u8> {
    let footer = footer_range(bytes);
    let mut tree = Cursor(&bytes[footer.clone()]).value(12);
    edit(&mut tree);
    let mut out = bytes[..footer.start].to_vec();
    let start = out.len();
    encode_value(&mut out, &tree);
    let len = (out.len() - start) as u32;
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(b"PAR1");
    out
}

pub fn decoded(bytes: &[u8]) -> (Thrift, usize) {
    let mut cursor = Cursor(bytes);
    let tree = cursor.value(12);
    (tree, bytes.len() - cursor.0.len())
}

pub fn encoded(tree: &Thrift) -> Vec<u8> {
    let mut out = Vec::new();
    encode_value(&mut out, tree);
    out
}

#[derive(Clone, Copy)]
pub enum Level {
    Struct,
    List,
    Map,
}

fn schema_element(
    primitive: bool,
    repetition: i32,
    name: &str,
    children: i32,
    converted: Option<i32>,
) -> Thrift {
    let mut fields = Vec::new();
    if primitive {
        fields.push((1, Thrift::I32(1)));
    }
    fields.push((3, Thrift::I32(repetition)));
    fields.push((4, Thrift::Binary(name.as_bytes().to_vec())));
    if children > 0 {
        fields.push((5, Thrift::I32(children)));
    }
    if let Some(converted) = converted {
        fields.push((6, Thrift::I32(converted)));
    }
    Thrift::Struct(fields)
}

fn file_of(elements: Vec<Thrift>) -> Vec<u8> {
    let footer = Thrift::Struct(vec![
        (1, Thrift::I32(1)),
        (2, Thrift::List(12, elements)),
        (3, Thrift::I64(0)),
        (4, Thrift::List(12, Vec::new())),
    ]);
    let mut out = b"PAR1".to_vec();
    let body = encoded(&footer);
    out.extend_from_slice(&body);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(b"PAR1");
    out
}

pub fn file_with_nested_levels(levels: &[Level]) -> Vec<u8> {
    let mut elements = vec![schema_element(false, 0, "schema", 1, None)];
    for (index, level) in levels.iter().enumerate() {
        let name = format!("g{index}");
        match level {
            Level::Struct => elements.push(schema_element(false, 1, &name, 1, None)),
            Level::List => {
                elements.push(schema_element(false, 1, &name, 1, Some(3)));
                elements.push(schema_element(false, 2, "list", 1, None));
            }
            Level::Map => {
                elements.push(schema_element(false, 1, &name, 1, Some(1)));
                elements.push(schema_element(false, 2, "key_value", 2, None));
                elements.push(schema_element(true, 0, "key", 0, None));
            }
        }
    }
    elements.push(schema_element(true, 1, "leaf", 0, None));
    file_of(elements)
}

pub fn footer_with_nested_groups(depth: usize) -> Vec<u8> {
    file_with_nested_levels(&vec![Level::Struct; depth])
}

pub fn file_with_sibling_columns(columns: usize, groups_each: usize) -> Vec<u8> {
    let mut elements = vec![schema_element(false, 0, "schema", columns as i32, None)];
    for column in 0..columns {
        for level in 0..groups_each {
            elements.push(schema_element(
                false,
                1,
                &format!("c{column}g{level}"),
                1,
                None,
            ));
        }
        elements.push(schema_element(true, 1, &format!("c{column}"), 0, None));
    }
    file_of(elements)
}

pub fn file_with_unterminated_groups(groups: usize) -> Vec<u8> {
    let mut elements = vec![schema_element(false, 0, "schema", 1, None)];
    for index in 0..groups {
        elements.push(schema_element(false, 1, &format!("g{index}"), 1, None));
    }
    file_of(elements)
}

pub fn file_with_schema_declarations(declarations: &[i32], leaves: usize) -> Vec<u8> {
    let mut elements = Vec::new();
    for (index, declared) in declarations.iter().enumerate() {
        let name = if index == 0 {
            "schema".to_string()
        } else {
            format!("g{index}")
        };
        elements.push(schema_element(
            false,
            i32::from(index != 0),
            &name,
            *declared,
            None,
        ));
    }
    for index in 0..leaves {
        elements.push(schema_element(true, 1, &format!("c{index}"), 0, None));
    }
    file_of(elements)
}
