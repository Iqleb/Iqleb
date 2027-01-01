use crate::common::options::options_for;
use std::path::{Path, PathBuf};

use iqleb_core::{convert, ConvertReport, IqlebError, OutputFormat};

pub fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("stata")
}

pub fn fixture(name: &str) -> PathBuf {
    fixtures().join(name)
}

pub fn bytes_of(name: &str) -> Vec<u8> {
    std::fs::read(fixture(name)).unwrap()
}

pub fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

pub fn convert_file(
    input: &Path,
    to: OutputFormat,
) -> Result<(PathBuf, ConvertReport), IqlebError> {
    let output = input.with_extension(to.extension());
    let options = options_for(to);
    let report = convert(input, &output, &options, |_| {})?;
    Ok((output, report))
}

pub fn refusal(input: &Path) -> String {
    convert_file(input, OutputFormat::Csv)
        .map(|_| String::new())
        .expect_err("the file should be refused")
        .to_string()
}

pub struct Column<'a> {
    pub code: u8,
    pub name: &'a str,
    pub format: &'a str,
    pub value_label: &'a str,
}

pub struct OldFile<'a> {
    pub release: u8,
    pub big_endian: bool,
    pub columns: Vec<Column<'a>>,
    pub rows: Vec<Vec<u8>>,
    pub labels: Vec<u8>,
    pub declared_rows: Option<i32>,
}

pub fn column<'a>(code: u8, name: &'a str, format: &'a str, value_label: &'a str) -> Column<'a> {
    Column {
        code,
        name,
        format,
        value_label,
    }
}

pub fn old_file(columns: Vec<Column<'_>>, rows: Vec<Vec<u8>>) -> OldFile<'_> {
    OldFile {
        release: 114,
        big_endian: false,
        columns,
        rows,
        labels: Vec::new(),
        declared_rows: None,
    }
}

impl OldFile<'_> {
    pub fn int(&self, value: i64, width: usize) -> Vec<u8> {
        let bytes = value.to_le_bytes();
        let mut slice = bytes[..width].to_vec();
        if self.big_endian {
            slice.reverse();
        }
        slice
    }

    fn padded(text: &str, width: usize) -> Vec<u8> {
        let mut bytes = text.as_bytes().to_vec();
        bytes.resize(width, 0);
        bytes
    }

    pub fn bytes(&self) -> Vec<u8> {
        let count = self.columns.len();
        let format_width = if self.release == 113 { 12 } else { 49 };
        let mut out = vec![self.release, if self.big_endian { 1 } else { 2 }, 1, 0];
        out.extend(self.int(count as i64, 2));
        out.extend(self.int(
            i64::from(self.declared_rows.unwrap_or(self.rows.len() as i32)),
            4,
        ));
        out.extend(Self::padded("", 81));
        out.extend(Self::padded("", 18));
        out.extend(self.columns.iter().map(|c| c.code));
        for column in &self.columns {
            out.extend(Self::padded(column.name, 33));
        }
        out.extend(vec![0; (count + 1) * 2]);
        for column in &self.columns {
            out.extend(Self::padded(column.format, format_width));
        }
        for column in &self.columns {
            out.extend(Self::padded(column.value_label, 33));
        }
        out.extend(vec![0; count * 81]);
        out.extend([0; 5]);
        for row in &self.rows {
            out.extend(row);
        }
        out.extend(&self.labels);
        out
    }
}

pub fn label_table(big_endian: bool, name: &str, entries: &[(i32, &str)]) -> Vec<u8> {
    let int = |value: u32| {
        let mut bytes = value.to_le_bytes().to_vec();
        if big_endian {
            bytes.reverse();
        }
        bytes
    };
    let mut text = Vec::new();
    let mut offsets = Vec::new();
    for (_, label) in entries {
        offsets.push(text.len() as u32);
        text.extend(label.as_bytes());
        text.push(0);
    }
    let mut table = int(entries.len() as u32);
    table.extend(int(text.len() as u32));
    for offset in offsets {
        table.extend(int(offset));
    }
    for (value, _) in entries {
        table.extend(int(*value as u32));
    }
    table.extend(text);
    let mut out = int(table.len() as u32);
    let mut name = name.as_bytes().to_vec();
    name.resize(33, 0);
    out.extend(name);
    out.extend([0; 3]);
    out.extend(table);
    out
}
