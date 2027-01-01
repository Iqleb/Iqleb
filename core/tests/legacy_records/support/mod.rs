use iqleb_core::{convert, ConvertOptions, CsvOptions, FixedWidths, IqlebError, OutputFormat};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct Field {
    pub name: &'static str,
    pub kind: u8,
    pub length: u8,
    pub decimals: u8,
    pub flags: u8,
}

pub fn field(name: &'static str, kind: u8, length: u8, decimals: u8) -> Field {
    Field {
        name,
        kind,
        length,
        decimals,
        flags: 0,
    }
}

pub fn flagged(name: &'static str, kind: u8, length: u8, flags: u8) -> Field {
    Field {
        flags,
        ..field(name, kind, length, 0)
    }
}

pub fn pad(text: &[u8], length: usize) -> Vec<u8> {
    let mut bytes = text.to_vec();
    bytes.resize(length, b' ');
    bytes
}

pub fn right(text: &str, length: usize) -> Vec<u8> {
    format!("{text:>length$}").into_bytes()
}

pub fn record(flag: u8, cells: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = vec![flag];
    for cell in cells {
        bytes.extend_from_slice(cell);
    }
    bytes
}

pub fn table(version: u8, driver: u8, fields: &[Field], records: &[Vec<u8>]) -> Vec<u8> {
    let record_len = 1 + fields.iter().map(|f| usize::from(f.length)).sum::<usize>();
    let header_len = 32 + 32 * fields.len() + 1;
    let mut bytes = vec![0u8; 32];
    bytes[0] = version;
    bytes[1..4].copy_from_slice(&[26, 10, 24]);
    bytes[4..8].copy_from_slice(&(records.len() as u32).to_le_bytes());
    bytes[8..10].copy_from_slice(&(header_len as u16).to_le_bytes());
    bytes[10..12].copy_from_slice(&(record_len as u16).to_le_bytes());
    bytes[29] = driver;
    for f in fields {
        let mut descriptor = [0u8; 32];
        descriptor[..f.name.len()].copy_from_slice(f.name.as_bytes());
        descriptor[11] = f.kind;
        descriptor[16] = f.length;
        descriptor[17] = f.decimals;
        descriptor[18] = f.flags;
        bytes.extend_from_slice(&descriptor);
    }
    bytes.push(0x0D);
    for r in records {
        assert_eq!(r.len(), record_len);
        bytes.extend_from_slice(r);
    }
    bytes.push(0x1A);
    bytes
}

pub fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).expect("write fixture");
    path
}

pub fn to_csv(input: &Path, csv: &CsvOptions) -> Result<String, IqlebError> {
    let output = input.with_extension("out.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        csv: csv.clone(),
        ..Default::default()
    };
    convert(input, &output, &options, |_| {})?;
    Ok(std::fs::read_to_string(output).expect("read converted CSV"))
}

pub fn dbf_csv(input: &Path) -> String {
    to_csv(input, &CsvOptions::default()).expect("conversion succeeds")
}

pub fn convert_table(fields: &[Field], rows: &[Vec<u8>], version: u8) -> String {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "t.dbf", &table(version, 0x03, fields, rows));
    dbf_csv(&path)
}

pub fn refusal(input: &Path, csv: &CsvOptions) -> String {
    to_csv(input, csv)
        .expect_err("conversion is refused")
        .to_string()
}

pub fn widths(spec: &str) -> CsvOptions {
    CsvOptions {
        fixed_widths: Some(Arc::new(FixedWidths::parse(spec).expect("valid layout"))),
        ..Default::default()
    }
}
