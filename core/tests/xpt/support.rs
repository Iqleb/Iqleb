use std::path::{Path, PathBuf};

use iqleb_core::{convert, ConvertOptions, ConvertReport, IqlebError, OutputFormat, SheetSelector};

pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/xpt")
        .join(name)
}

pub fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

pub fn convert_member(
    input: &Path,
    to: OutputFormat,
    sheet: Option<SheetSelector>,
) -> Result<(PathBuf, ConvertReport), IqlebError> {
    let output = input.with_extension(to.extension());
    let options = ConvertOptions {
        to,
        sheet,
        ..Default::default()
    };
    let report = convert(input, &output, &options, |_| {})?;
    Ok((output, report))
}

pub fn convert_file(
    input: &Path,
    to: OutputFormat,
) -> Result<(PathBuf, ConvertReport), IqlebError> {
    convert_member(input, to, None)
}

pub fn csv_of(bytes: &[u8]) -> String {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "built.xpt", bytes);
    let (output, _) = convert_file(&input, OutputFormat::Csv).unwrap();
    std::fs::read_to_string(output).unwrap()
}

pub fn refusal(input: &Path) -> String {
    convert_file(input, OutputFormat::Csv)
        .expect_err("the file should be refused")
        .to_string()
}

pub struct Variable<'a> {
    pub name: &'a str,
    pub numeric: bool,
    pub width: usize,
    pub format: &'a str,
    pub format_width: u16,
    pub label: &'a str,
}

pub fn numeric<'a>(name: &'a str, width: usize) -> Variable<'a> {
    Variable {
        name,
        numeric: true,
        width,
        format: "",
        format_width: 0,
        label: "",
    }
}

pub fn character<'a>(name: &'a str, width: usize) -> Variable<'a> {
    Variable {
        numeric: false,
        ..numeric(name, width)
    }
}

pub struct Member<'a> {
    pub name: &'a str,
    pub variables: Vec<Variable<'a>>,
    pub rows: Vec<Vec<Vec<u8>>>,
}

pub fn header(kind: &str, tail: &str) -> Vec<u8> {
    format!("HEADER RECORD*******{kind:<8}HEADER RECORD!!!!!!!{tail:<32}").into_bytes()
}

fn padded(bytes: &[u8], width: usize) -> Vec<u8> {
    let mut out = bytes.to_vec();
    out.resize(width, b' ');
    out
}

pub fn pad_records(bytes: &mut Vec<u8>) {
    let len = bytes.len().div_ceil(80) * 80;
    bytes.resize(len, b' ');
}

fn namestr(variable: &Variable, position: usize, number: u16) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend((if variable.numeric { 1u16 } else { 2 }).to_be_bytes());
    out.extend(0u16.to_be_bytes());
    out.extend((variable.width as u16).to_be_bytes());
    out.extend(number.to_be_bytes());
    out.extend(padded(variable.name.as_bytes(), 8));
    out.extend(padded(variable.label.as_bytes(), 40));
    out.extend(padded(variable.format.as_bytes(), 8));
    out.extend(variable.format_width.to_be_bytes());
    out.extend(0u16.to_be_bytes());
    out.extend(0u16.to_be_bytes());
    out.extend([0, 0]);
    out.extend(padded(b"", 8));
    out.extend([0; 4]);
    out.extend((position as u32).to_be_bytes());
    out.resize(140, 0);
    out
}

pub fn member_bytes(member: &Member) -> Vec<u8> {
    let mut out = header("MEMBER", "000000000000000001600000000140  ");
    out.extend(header("DSCRPTR", "000000000000000000000000000000  "));
    out.extend(padded(
        format!("SAS     {:<8}SASDATA 9.4     X64_10PR", member.name).as_bytes(),
        80,
    ));
    out.extend(padded(b"26OCT26:10:00:00", 80));
    out.extend(header(
        "NAMESTR",
        &format!("000000{:04}00000000000000000000  ", member.variables.len()),
    ));
    let mut position = 0;
    let mut descriptions = Vec::new();
    for (index, variable) in member.variables.iter().enumerate() {
        descriptions.extend(namestr(variable, position, index as u16 + 1));
        position += variable.width;
    }
    pad_records(&mut descriptions);
    out.extend(descriptions);
    out.extend(header("OBS", "000000000000000000000000000000  "));
    let mut data: Vec<u8> = member.rows.iter().flatten().flatten().copied().collect();
    pad_records(&mut data);
    out.extend(data);
    out
}

pub fn library(members: &[Member]) -> Vec<u8> {
    let mut out = header("LIBRARY", "000000000000000000000000000000  ");
    out.extend(padded(b"SAS     SAS     SASLIB  9.4     X64_10PR", 80));
    out.extend(padded(b"26OCT26:10:00:00", 80));
    for member in members {
        out.extend(member_bytes(member));
    }
    out
}

pub fn single(variables: Vec<Variable>, rows: Vec<Vec<Vec<u8>>>) -> Vec<u8> {
    library(&[Member {
        name: "DATA",
        variables,
        rows,
    }])
}

pub fn text(value: &str, width: usize) -> Vec<u8> {
    padded(value.as_bytes(), width)
}
