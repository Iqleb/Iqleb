use std::path::Path;

use super::input::{invalid, Cursor, Input};
use super::text::decode_field;
use crate::convert::admission::too_large;
use crate::read::guard::Charged;
use crate::IqlebError;

pub(super) const MAX_VARIABLES: u64 = 120_000;
const VARIABLE_CAPACITY: usize = 120_000;
pub(super) const MAX_ROW_BYTES: u64 = 16 * 1024 * 1024;
const MAX_CHARACTERISTICS: u32 = 1_000_000;
const HEADER_PROBE: u64 = 128 * 1024;
const MAP_ENTRIES: usize = 14;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Byte,
    Int,
    Long,
    Float,
    Double,
    Str(usize),
    StrL,
}

impl Kind {
    pub(super) fn width(self) -> usize {
        match self {
            Kind::Byte => 1,
            Kind::Int => 2,
            Kind::Long | Kind::Float => 4,
            Kind::Double | Kind::StrL => 8,
            Kind::Str(width) => width,
        }
    }

    pub(super) fn declared(self) -> String {
        match self {
            Kind::Byte => "byte".into(),
            Kind::Int => "int".into(),
            Kind::Long => "long".into(),
            Kind::Float => "float".into(),
            Kind::Double => "double".into(),
            Kind::Str(width) => format!("str{width}"),
            Kind::StrL => "strL".into(),
        }
    }
}

pub(super) struct Variable {
    pub(super) name: String,
    pub(super) kind: Kind,
    pub(super) display_format: String,
    pub(super) label: String,
    pub(super) value_label: String,
    pub(super) offset: usize,
}

pub(super) struct Layout {
    pub(super) release: u16,
    pub(super) big_endian: bool,
    pub(super) utf8: bool,
    pub(super) rows: u64,
    pub(super) variables: Vec<Variable>,
    pub(super) row_len: usize,
    pub(super) data_start: u64,
    pub(super) strls: Option<(u64, u64)>,
    pub(super) strl_version_bits: u32,
    pub(super) strl_offset_width: usize,
    pub(super) labels: (u64, u64),
    pub(super) xml: bool,
}

struct Widths {
    name: usize,
    format: usize,
    label: usize,
}

pub(super) fn read_layout(input: &mut Input) -> Result<Layout, IqlebError> {
    let head = input.read(0, input.len.min(HEADER_PROBE))?;
    let head: &[u8] = &head;
    if head.starts_with(b"<stata_dta>") {
        return xml_layout(input, head);
    }
    match head.first() {
        Some(113..=115) => old_layout(input, head),
        Some(release @ 102..=112) if matches!(head.get(1), Some(1 | 2)) => Err(invalid(
            input.path(),
            format!(
                "Stata release {release} files are not supported — Iqleb reads release 113 to 119 (Stata 8 to 18)"
            ),
        )),
        _ => Err(invalid(input.path(), "it does not start like a Stata data file")),
    }
}

fn storage_kind(code: u64, xml: bool) -> Option<Kind> {
    if xml {
        match code {
            1..=2045 => Some(Kind::Str(code as usize)),
            32768 => Some(Kind::StrL),
            65526 => Some(Kind::Double),
            65527 => Some(Kind::Float),
            65528 => Some(Kind::Long),
            65529 => Some(Kind::Int),
            65530 => Some(Kind::Byte),
            _ => None,
        }
    } else {
        match code {
            1..=244 => Some(Kind::Str(code as usize)),
            251 => Some(Kind::Byte),
            252 => Some(Kind::Int),
            253 => Some(Kind::Long),
            254 => Some(Kind::Float),
            255 => Some(Kind::Double),
            _ => None,
        }
    }
}

fn check_counts(path: &Path, variables: u64) -> Result<(), IqlebError> {
    if variables == 0 {
        return Err(IqlebError::EmptyInput {
            path: path.display().to_string(),
            detail: crate::Detail::None,
        });
    }
    if variables > MAX_VARIABLES {
        return Err(invalid(
            path,
            format!("it declares {variables} variables; Iqleb reads at most {MAX_VARIABLES}"),
        ));
    }
    Ok(())
}

fn fixed_fields(
    input: &Input,
    bytes: &[u8],
    width: usize,
    count: usize,
    utf8: bool,
    what: &str,
) -> Result<Vec<String>, IqlebError> {
    bytes
        .chunks_exact(width)
        .take(count)
        .map(|field| {
            decode_field(field, utf8)
                .ok_or_else(|| invalid(input.path(), format!("a {what} is not valid text")))
        })
        .collect()
}

fn assemble(
    input: &Input,
    xml: bool,
    codes: Vec<u64>,
    names: Vec<String>,
    formats: Vec<String>,
    value_labels: Vec<String>,
    labels: Vec<String>,
) -> Result<(Vec<Variable>, usize), IqlebError> {
    let mut offset = 0usize;
    let mut variables = Vec::with_capacity(codes.len().min(VARIABLE_CAPACITY));
    let columns = names.into_iter().zip(formats).zip(value_labels).zip(labels);
    for (code, (((name, display_format), value_label), label)) in codes.into_iter().zip(columns) {
        let kind = storage_kind(code, xml).ok_or_else(|| {
            invalid(
                input.path(),
                format!("column '{name}' has the unknown storage type {code}"),
            )
        })?;
        variables.push(Variable {
            name,
            kind,
            display_format,
            label,
            value_label,
            offset,
        });
        offset += kind.width();
        if offset as u64 > MAX_ROW_BYTES {
            return Err(too_large(
                input.path(),
                "a Stata row",
                offset,
                MAX_ROW_BYTES as usize,
            ));
        }
    }
    Ok((variables, offset))
}

fn old_layout(input: &mut Input, head: &[u8]) -> Result<Layout, IqlebError> {
    let release = u16::from(head[0]);
    let big_endian = match head.get(1) {
        Some(1) => true,
        Some(2) => false,
        _ => return Err(input.damaged("byte order marker")),
    };
    let mut cursor = Cursor::new(head, big_endian);
    cursor.take(4).ok_or_else(|| input.truncated())?;
    let signed = |value: u64, bits: u32| {
        let shift = 64 - bits;
        (((value << shift) as i64) >> shift).max(-1)
    };
    let variables = signed(cursor.uint(2).ok_or_else(|| input.truncated())?, 16);
    let rows = signed(cursor.uint(4).ok_or_else(|| input.truncated())?, 32);
    if variables < 0 || rows < 0 {
        return Err(input.damaged("header"));
    }
    check_counts(input.path(), variables as u64)?;
    let count = variables as usize;
    let widths = Widths {
        name: 33,
        format: if release == 113 { 12 } else { 49 },
        label: 81,
    };
    let mut at = 109u64;
    let mut section = |input: &mut Input, len: usize| -> Result<Charged<Vec<u8>>, IqlebError> {
        let bytes = input.read(at, len as u64)?;
        at += len as u64;
        Ok(bytes)
    };
    let codes = section(input, count)?
        .iter()
        .map(|b| u64::from(*b))
        .collect();
    let names = section(input, count * widths.name)?;
    let _ = section(input, (count + 1) * 2)?;
    let formats = section(input, count * widths.format)?;
    let value_labels = section(input, count * 33)?;
    let labels = section(input, count * widths.label)?;
    let names = fixed_fields(input, &names, widths.name, count, false, "column name")?;
    let formats = fixed_fields(
        input,
        &formats,
        widths.format,
        count,
        false,
        "display format",
    )?;
    let value_labels = fixed_fields(input, &value_labels, 33, count, false, "value label name")?;
    let labels = fixed_fields(input, &labels, widths.label, count, false, "variable label")?;
    let mut seen = 0u32;
    loop {
        let entry = input.read(at, 5)?;
        let mut cursor = Cursor::new(&entry, big_endian);
        let kind = cursor.uint(1).unwrap_or(0);
        let len = cursor.uint(4).unwrap_or(0) as u32 as i32;
        at += 5;
        if kind == 0 && len == 0 {
            break;
        }
        seen += 1;
        if len < 0 || seen > MAX_CHARACTERISTICS {
            return Err(input.damaged("characteristics section"));
        }
        at += len as u64;
    }
    let (variables, row_len) = assemble(input, false, codes, names, formats, value_labels, labels)?;
    let data_len = (rows as u64)
        .checked_mul(row_len as u64)
        .ok_or_else(|| input.truncated())?;
    let data_end = at.checked_add(data_len).ok_or_else(|| input.truncated())?;
    if data_end > input.len {
        return Err(input.truncated());
    }
    Ok(Layout {
        release,
        big_endian,
        utf8: false,
        rows: rows as u64,
        variables,
        row_len,
        data_start: at,
        strls: None,
        strl_version_bits: 0,
        strl_offset_width: 0,
        labels: (data_end, input.len),
        xml: false,
    })
}

fn section_fits(map: &[u64; MAP_ENTRIES], index: usize, name: &str, len: u64) -> bool {
    let tags = (name.len() * 2 + "<></>".len()) as u64;
    map[index + 1] - map[index] == tags + len
}

fn xml_layout(input: &mut Input, head: &[u8]) -> Result<Layout, IqlebError> {
    let damaged = |input: &Input| input.damaged("header");
    let mut cursor = Cursor::new(head, false);
    cursor
        .tag("<stata_dta><header><release>")
        .ok_or_else(|| damaged(input))?;
    let release = cursor
        .take(3)
        .and_then(|digits| std::str::from_utf8(digits).ok())
        .and_then(|digits| digits.parse::<u16>().ok())
        .ok_or_else(|| damaged(input))?;
    if !(117..=119).contains(&release) {
        return Err(invalid(
            input.path(),
            format!("Stata release {release} is not supported — Iqleb reads release 113 to 119 (Stata 8 to 18)"),
        ));
    }
    cursor
        .tag("</release><byteorder>")
        .ok_or_else(|| damaged(input))?;
    let big_endian = match cursor.take(3) {
        Some(b"MSF") => true,
        Some(b"LSF") => false,
        _ => return Err(damaged(input)),
    };
    cursor.big_endian = big_endian;
    cursor
        .tag("</byteorder><K>")
        .ok_or_else(|| damaged(input))?;
    let variables = cursor
        .uint(if release == 119 { 4 } else { 2 })
        .ok_or_else(|| damaged(input))?;
    check_counts(input.path(), variables)?;
    cursor.tag("</K><N>").ok_or_else(|| damaged(input))?;
    let rows = cursor
        .uint(if release == 117 { 4 } else { 8 })
        .ok_or_else(|| damaged(input))?;
    cursor.tag("</N><label>").ok_or_else(|| damaged(input))?;
    let label_len = cursor
        .uint(if release == 117 { 1 } else { 2 })
        .ok_or_else(|| damaged(input))?;
    cursor
        .take(label_len as usize)
        .ok_or_else(|| damaged(input))?;
    cursor
        .tag("</label><timestamp>")
        .ok_or_else(|| damaged(input))?;
    let stamp_len = cursor.uint(1).ok_or_else(|| damaged(input))?;
    cursor
        .take(stamp_len as usize)
        .ok_or_else(|| damaged(input))?;
    cursor
        .tag("</timestamp></header><map>")
        .ok_or_else(|| damaged(input))?;
    let mut map = [0u64; MAP_ENTRIES];
    for entry in &mut map {
        *entry = cursor.uint(8).ok_or_else(|| damaged(input))?;
    }
    cursor.tag("</map>").ok_or_else(|| damaged(input))?;
    if map.windows(2).any(|pair| pair[0] > pair[1]) {
        return Err(input.damaged("section map"));
    }
    if map[MAP_ENTRIES - 1] > input.len {
        return Err(input.truncated());
    }
    let utf8 = release >= 118;
    let widths = if utf8 {
        Widths {
            name: 129,
            format: 57,
            label: 321,
        }
    } else {
        Widths {
            name: 33,
            format: 49,
            label: 81,
        }
    };
    let count = variables as usize;
    let sections = [
        (2, "variable_types", count * 2),
        (3, "varnames", count * widths.name),
        (5, "formats", count * widths.format),
        (6, "value_label_names", count * widths.name),
        (7, "variable_labels", count * widths.label),
    ];
    for (index, name, len) in sections {
        if !section_fits(&map, index, name, len as u64) {
            return Err(input.damaged("section map"));
        }
    }
    let section =
        |input: &mut Input, index: usize, tag: &str, len: usize| -> Result<Vec<u8>, IqlebError> {
            let bytes = input.read(map[index], (tag.len() + len) as u64)?;
            if !bytes.starts_with(tag.as_bytes()) {
                return Err(input.damaged("section map"));
            }
            Ok(bytes[tag.len()..].to_vec())
        };
    let types = section(input, 2, "<variable_types>", count * 2)?;
    let codes = types
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| super::input::uint_of(pair, big_endian))
        .collect();
    let names = section(input, 3, "<varnames>", count * widths.name)?;
    let formats = section(input, 5, "<formats>", count * widths.format)?;
    let value_labels = section(input, 6, "<value_label_names>", count * widths.name)?;
    let labels = section(input, 7, "<variable_labels>", count * widths.label)?;
    let names = fixed_fields(input, &names, widths.name, count, utf8, "column name")?;
    let formats = fixed_fields(
        input,
        &formats,
        widths.format,
        count,
        utf8,
        "display format",
    )?;
    let value_labels = fixed_fields(
        input,
        &value_labels,
        widths.name,
        count,
        utf8,
        "value label name",
    )?;
    let labels = fixed_fields(input, &labels, widths.label, count, utf8, "variable label")?;
    let (variables, row_len) = assemble(input, true, codes, names, formats, value_labels, labels)?;
    let data_start = map[9] + "<data>".len() as u64;
    let data_len = rows
        .checked_mul(row_len as u64)
        .ok_or_else(|| input.truncated())?;
    let data_end = data_start
        .checked_add(data_len)
        .and_then(|end| end.checked_add("</data>".len() as u64))
        .ok_or_else(|| input.truncated())?;
    if data_end > map[10] {
        return Err(input.truncated());
    }
    if !section_fits(&map, 9, "data", data_len) {
        return Err(input.damaged("section map"));
    }
    let (version_bits, offset_width) = match release {
        117 => (32, 4),
        118 => (16, 8),
        _ => (24, 8),
    };
    Ok(Layout {
        release,
        big_endian,
        utf8,
        rows,
        variables,
        row_len,
        data_start,
        strls: Some((map[10] + "<strls>".len() as u64, map[11])),
        strl_version_bits: version_bits,
        strl_offset_width: offset_width,
        labels: (map[11] + "<value_labels>".len() as u64, map[12]),
        xml: true,
    })
}
