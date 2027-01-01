use calamine::{Data, Error as CalamineError, ExcelDateTime, ExcelDateTimeType, Range, XlsbError};
use quick_xml::escape::unescape;
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, BufReader, Cursor, Read, Seek, SeekFrom, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::read::dimensions::{
    group_digits, legacy_span_size, reject_if_legacy_cells_oversized, Extent, MAX_EXCEL_COLUMNS,
};
use crate::read::excel::styles::{date_like_format, date_only_format};
use crate::read::guard::Budget;
use crate::read::xml_attributes::unchecked_attributes;
use crate::write::first_failure::FirstFailure;
use crate::{Detail, IqlebError};
use strings::{SharedItems, TextCharge};

const BEGIN_SHEET: [u8; 2] = [0x81, 0x01];
const BEGIN_SHEET_DATA: u16 = 0x91;
const END_SHEET_DATA: u16 = 0x92;
const ROW_HEADER: u16 = 0x00;
const CELL_BLANK: u16 = 0x01;
const CELL_RK: u16 = 0x02;
const CELL_ERROR: u16 = 0x03;
const CELL_REAL: u16 = 0x05;
const CELL_ST: u16 = 0x06;
const CELL_ISST: u16 = 0x07;
const FMLA_STRING: u16 = 0x08;
const SST_ITEM: u16 = 0x13;
const FMLA_ERROR: u16 = 0x0B;
const SHORT_FIRST: u16 = 0x0C;
const SHORT_RK: u16 = 0x0D;
const SHORT_REAL: u16 = 0x10;
const SHORT_ERROR: u16 = 0x0E;
const SHORT_ST: u16 = 0x11;
const SHORT_ISST: u16 = 0x12;
const SHORT_LAST: u16 = 0x12;
const SHORT_TO_FULL: u16 = 0x0B;
const CELL_RSTRING: u16 = 0x3E;
const MAX_CELL_RECORD: usize = 1 << 20;
const MAX_ROW: u32 = 0x0010_0000;
const ROW_WORDS: usize = (MAX_ROW as usize + 1).div_ceil(64);
const SHORT_MIN_BODY: [usize; 7] = [4, 8, 5, 5, 12, 8, 8];
const FULL_MIN_BODY: [usize; 11] = [8, 12, 9, 9, 16, 12, 12, 12, 16, 9, 9];
const FMLA_ERROR_MIN_BODY: usize = 9;
const WS_DIM: u16 = 0x94;
const WS_DIM_MIN_BODY: usize = 16;
const ROW_HEADER_MIN_BODY: usize = 4;
const BINARY_INDEX_PREFIX: &str = "binaryindex";
const FMT: u16 = 0x2C;
const BEGIN_CELL_XFS: u16 = 0x269;
const END_CELL_XFS: u16 = 0x26A;
const XF: u16 = 0x2F;
const XF_MIN_BODY: usize = 4;
const FMT_MIN_BODY: usize = 6;
const STYLE_INDEX_MASK: u32 = 0x00FF_FFFF;
const RK_BODY: usize = 12;
const RK_INTEGER_FLAG: u8 = 0x02;
const RK_DIVIDE_FLAG: u8 = 0x01;
const KNOWN_ERRORS: [u8; 8] = [0x00, 0x07, 0x0F, 0x17, 0x1D, 0x24, 0x2A, 0x2B];
const WORKSHEET_PREFIX: &str = "xl/worksheets/";
const SHARED_STRINGS: &str = "xl/sharedstrings.bin";
const STYLES: &str = "xl/styles.bin";
const WORKBOOK_RELATIONSHIPS: &str = "xl/_rels/workbook.bin.rels";
const SHEET_FOLDERS: [&str; 4] = ["worksheets", "macrosheets", "dialogsheets", "chartsheets"];
const WORKBOOK: &str = "xl/workbook.bin";
const WB_PROP: u16 = 0x99;
const DATE_STYLE: u8 = 1;
const EPOCH_STYLE: u8 = 2;
const EPOCH_DATE: &str = "1904-01-01";

fn epoch_marker() -> f64 {
    f64::from_bits(1)
}

fn is_epoch_marker(cell: &Data) -> bool {
    matches!(cell, Data::DateTime(date)
        if *date == ExcelDateTime::new(epoch_marker(), ExcelDateTimeType::DateTime, true))
}

pub(super) fn restore_epoch_dates(range: &mut Range<Data>) {
    let (row, column) = range.start().unwrap_or_default();
    let found: Vec<(u32, u32)> = range
        .used_cells()
        .filter(|(_, _, cell)| is_epoch_marker(cell))
        .map(|(r, c, _)| (row + r as u32, column + c as u32))
        .collect();
    for position in found {
        range.set_value(position, Data::DateTimeIso(EPOCH_DATE.to_string()));
    }
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}

#[derive(Debug)]
struct DamagedPart;

impl std::fmt::Display for DamagedPart {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a record is smaller than its kind")
    }
}

impl std::error::Error for DamagedPart {}

fn is_damaged(error: &io::Error) -> bool {
    error
        .get_ref()
        .is_some_and(|inner| inner.is::<DamagedPart>())
}

pub(super) fn read_type(input: &mut impl Read) -> io::Result<Option<u16>> {
    let mut byte = [0u8; 1];
    if input.read(&mut byte)? == 0 {
        return Ok(None);
    }
    if byte[0] & 0x80 == 0 {
        return Ok(Some(u16::from(byte[0])));
    }
    let low = u16::from(byte[0] & 0x7F);
    input.read_exact(&mut byte)?;
    Ok(Some(low + (u16::from(byte[0] & 0x7F) << 7)))
}

pub(super) fn read_len(input: &mut impl Read) -> io::Result<usize> {
    let mut len = 0usize;
    for shift in 0..4 {
        let mut byte = [0u8; 1];
        input.read_exact(&mut byte)?;
        len += usize::from(byte[0] & 0x7F) << (7 * shift);
        if byte[0] & 0x80 == 0 {
            break;
        }
    }
    Ok(len)
}

fn write_header(output: &mut impl Write, typ: u16, mut len: usize) -> io::Result<()> {
    if typ < 0x80 {
        output.write_all(&[typ as u8])?;
    } else {
        output.write_all(&[(typ & 0x7F) as u8 | 0x80, (typ >> 7) as u8])?;
    }
    loop {
        let byte = (len & 0x7F) as u8;
        len >>= 7;
        if len == 0 {
            return output.write_all(&[byte]);
        }
        output.write_all(&[byte | 0x80])?;
    }
}

fn blank_unknown_error(code: &mut u8) -> bool {
    let unknown = !KNOWN_ERRORS.contains(code);
    if unknown {
        *code = 0;
    }
    unknown
}

fn column_of(body: &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes(body.get(..4)?.try_into().ok()?))
}

fn is_whole_rk(rk: &[u8]) -> bool {
    rk[0] & (RK_INTEGER_FLAG | RK_DIVIDE_FLAG) == RK_INTEGER_FLAG
}

fn style_flags(date_styles: &[u8], style: &[u8]) -> u8 {
    let index = u32::from_le_bytes([style[0], style[1], style[2], style[3]]) & STYLE_INDEX_MASK;
    date_styles.get(index as usize).copied().unwrap_or(0)
}

fn is_date_style(date_styles: &[u8], style: &[u8]) -> bool {
    style_flags(date_styles, style) & DATE_STYLE != 0
}

fn is_epoch_style(date_styles: &[u8], style: &[u8]) -> bool {
    style_flags(date_styles, style) & EPOCH_STYLE != 0
}

fn write_real_from_rk(
    output: &mut impl Write,
    head: &[u8],
    rk: &[u8],
    epoch: bool,
) -> io::Result<()> {
    let mut value = f64::from(i32::from_le_bytes([rk[0], rk[1], rk[2], rk[3]]) >> 2);
    if epoch && value == 0.0 {
        value = epoch_marker();
    }
    write_header(output, CELL_REAL, 16)?;
    output.write_all(head)?;
    output.write_all(&value.to_le_bytes())
}

fn fits_text(text: &[u8]) -> bool {
    column_of(text).is_some_and(|units| 4 + 2 * u64::from(units) <= text.len() as u64)
}

fn write_string_record(
    output: &mut impl Write,
    typ: u16,
    head: &[u8],
    text: &[u8],
) -> io::Result<()> {
    write_header(output, typ, head.len() + text.len())?;
    output.write_all(head)?;
    output.write_all(text)
}

struct Copied<'a, R, W> {
    input: &'a mut R,
    output: &'a mut W,
}

impl<R: Read, W: Write> Read for Copied<'_, R, W> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.input.read(buffer)?;
        self.output.write_all(&buffer[..count])?;
        Ok(count)
    }
}

fn begins_data_again(input: &mut impl Read) -> io::Result<bool> {
    while let Some(typ) = read_type(input)? {
        let len = read_len(input)? as u64;
        if typ == BEGIN_SHEET_DATA {
            return Ok(true);
        }
        io::copy(&mut input.take(len), &mut io::sink())?;
    }
    Ok(false)
}

fn copy_tail(input: &mut impl Read, output: &mut impl Write) -> io::Result<()> {
    let mut tail = Copied { input, output };
    match begins_data_again(&mut tail) {
        Ok(true) => Err(io::Error::other(DamagedPart)),
        Err(error) if error.kind() != io::ErrorKind::UnexpectedEof => Err(error),
        _ => io::copy(&mut tail, &mut io::sink()).map(drop),
    }
}

fn rewrite_cells(
    input: &mut impl Read,
    output: &mut impl Write,
    extent: &mut Extent,
    charge: &mut TextCharge,
    date_styles: &[u8],
) -> io::Result<u64> {
    let mut column = u32::MAX;
    let mut row = 0;
    let mut rows_end = false;
    let mut data_begun = false;
    let mut rewritten = 0;
    let mut body = Vec::new();
    let mut occupied = [0_u64; MAX_EXCEL_COLUMNS as usize / 64];
    let mut top_row: Option<u32> = None;
    let mut rows_with_cells = [0_u64; ROW_WORDS];
    while let Some(typ) = read_type(input)? {
        let len = read_len(input)?;
        let is_cell = (0x01..=SHORT_LAST).contains(&typ) || typ == CELL_RSTRING;
        if !is_cell {
            if (typ == ROW_HEADER && len < ROW_HEADER_MIN_BODY)
                || (typ == WS_DIM && len < WS_DIM_MIN_BODY)
                || (typ == BEGIN_SHEET_DATA && data_begun)
            {
                return Err(io::Error::other(DamagedPart));
            }
            write_header(output, typ, len)?;
            if typ == ROW_HEADER && (4..=MAX_CELL_RECORD).contains(&len) {
                body.resize(len, 0);
                input
                    .read_exact(&mut body)
                    .map_err(|_| invalid("truncated row record"))?;
                output.write_all(&body)?;
                row = column_of(&body).unwrap_or(row);
                rows_end |= row > MAX_ROW;
                if top_row.is_some_and(|top| row < top)
                    && rows_with_cells
                        .get(row as usize / 64)
                        .is_some_and(|word| word >> (row % 64) & 1 == 1)
                {
                    return Err(invalid(
                        "row header returns to a row that already has cells",
                    ));
                }
                if top_row.is_none_or(|top| row > top) {
                    occupied.fill(0);
                    top_row = Some(row);
                }
            } else {
                let copied = io::copy(&mut input.take(len as u64), output)?;
                if copied != len as u64 {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
            }
            match typ {
                ROW_HEADER => column = u32::MAX,
                BEGIN_SHEET_DATA => {
                    data_begun = true;
                    column = u32::MAX;
                    row = 0;
                    rows_end = false;
                    top_row = None;
                    occupied.fill(0);
                    rows_with_cells.fill(0);
                }
                END_SHEET_DATA if data_begun => {
                    return copy_tail(input, output).map(|()| rewritten);
                }
                _ => {}
            }
            continue;
        }
        if len > MAX_CELL_RECORD {
            return Err(invalid("cell record is larger than any valid cell"));
        }
        body.resize(len, 0);
        input
            .read_exact(&mut body)
            .map_err(|_| invalid("truncated cell record"))?;
        let text_at = match typ {
            CELL_ST | FMLA_STRING => Some(8),
            CELL_RSTRING => Some(9),
            _ => None,
        };
        let too_small = (CELL_BLANK..=FMLA_ERROR).contains(&typ)
            && len < FULL_MIN_BODY[usize::from(typ - CELL_BLANK)];
        if too_small || text_at.is_some_and(|at| !body.get(at..).is_some_and(fits_text)) {
            return Err(io::Error::other(DamagedPart));
        }
        if (FMLA_STRING..=FMLA_ERROR).contains(&typ) {
            charge.formula(len as u64);
        }
        match typ {
            CELL_ST | FMLA_STRING => charge.inline(&body[8..]),
            CELL_RSTRING => charge.inline(&body[9..]),
            SHORT_ST => charge.inline(body.get(4..).unwrap_or_default()),
            CELL_ISST => charge.reference(body.get(8..).unwrap_or_default()),
            SHORT_ISST => charge.reference(body.get(4..).unwrap_or_default()),
            _ => {}
        }
        if typ == CELL_REAL
            && len >= 16
            && body[8..16] == [0; 8]
            && is_epoch_style(date_styles, &body[4..8])
        {
            body[8..16].copy_from_slice(&epoch_marker().to_le_bytes());
            rewritten += 1;
        } else if typ == SHORT_REAL
            && len >= 12
            && body[4..12] == [0; 8]
            && is_epoch_style(date_styles, &body[..4])
        {
            body[4..12].copy_from_slice(&epoch_marker().to_le_bytes());
            rewritten += 1;
        }
        match typ {
            SHORT_FIRST..=SHORT_LAST => {
                if len < SHORT_MIN_BODY[usize::from(typ - SHORT_FIRST)] {
                    return Err(invalid("short cell record is too small"));
                }
                if typ == SHORT_ST && !fits_text(&body[4..]) {
                    return Err(io::Error::other(DamagedPart));
                }
                if typ == SHORT_ERROR {
                    blank_unknown_error(&mut body[4]);
                }
                column = column.wrapping_add(1);
                if typ == SHORT_RK
                    && is_whole_rk(&body[4..])
                    && is_date_style(date_styles, &body[..4])
                {
                    let mut head = [0u8; 8];
                    head[..4].copy_from_slice(&column.to_le_bytes());
                    head[4..].copy_from_slice(&body[..4]);
                    write_real_from_rk(
                        output,
                        &head,
                        &body[4..],
                        is_epoch_style(date_styles, &body[..4]),
                    )?;
                } else {
                    write_header(output, typ - SHORT_TO_FULL, len + 4)?;
                    output.write_all(&column.to_le_bytes())?;
                    output.write_all(&body)?;
                }
                rewritten += 1;
            }
            FMLA_ERROR => {
                column = column_of(&body).unwrap_or(column);
                blank_unknown_error(&mut body[8]);
                write_header(output, CELL_ERROR, FMLA_ERROR_MIN_BODY)?;
                output.write_all(&body[..FMLA_ERROR_MIN_BODY])?;
                rewritten += 1;
            }
            CELL_RSTRING => {
                column = column_of(&body).unwrap_or(column);
                write_string_record(output, CELL_ST, &body[..8], &body[9..])?;
                rewritten += 1;
            }
            CELL_RK
                if len >= RK_BODY
                    && is_whole_rk(&body[8..])
                    && is_date_style(date_styles, &body[4..8]) =>
            {
                column = column_of(&body).unwrap_or(column);
                write_real_from_rk(
                    output,
                    &body[..8],
                    &body[8..],
                    is_epoch_style(date_styles, &body[4..8]),
                )?;
                rewritten += 1;
            }
            _ => {
                column = column_of(&body).unwrap_or(column);
                if typ == CELL_ERROR && len > 8 && blank_unknown_error(&mut body[8]) {
                    rewritten += 1;
                }
                write_header(output, typ, len)?;
                output.write_all(&body)?;
            }
        }
        if let Some(word) = occupied.get_mut(column as usize / 64) {
            let mask = 1_u64 << (column % 64);
            if *word & mask != 0 {
                return Err(invalid("duplicate cell coordinate"));
            }
            *word |= mask;
        }
        if let Some(word) = rows_with_cells.get_mut(row as usize / 64) {
            *word |= 1_u64 << (row % 64);
        }
        if !rows_end && typ != CELL_BLANK && typ != SHORT_FIRST {
            extent.include(row, column);
        }
    }
    Ok(rewritten)
}

fn rewrite_sheet(
    input: &mut impl Read,
    output: &mut impl Write,
    extent: &mut Extent,
    charge: &mut TextCharge,
    date_styles: &[u8],
) -> io::Result<u64> {
    let mut magic = [0u8; 2];
    let mut read = 0;
    while read < magic.len() {
        match input.read(&mut magic[read..])? {
            0 => break,
            n => read += n,
        }
    }
    let mut records = BufReader::new(Cursor::new(&magic[..read]).chain(input));
    if magic != BEGIN_SHEET {
        rewrite_cells(&mut records, &mut io::sink(), extent, charge, date_styles)?;
        return Ok(0);
    }
    rewrite_cells(&mut records, output, extent, charge, date_styles)
}

fn check_shared_strings(input: &mut impl Read) -> io::Result<()> {
    let mut body = Vec::new();
    while let Some(typ) = read_type(input)? {
        let len = read_len(input)?;
        if typ == SST_ITEM && (1..=MAX_CELL_RECORD).contains(&len) {
            body.resize(len, 0);
            input
                .read_exact(&mut body)
                .map_err(|_| invalid("truncated shared string record"))?;
        } else if io::copy(&mut input.take(len as u64), &mut io::sink())? != len as u64 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
    }
    Ok(())
}

#[cfg(test)]
thread_local! {
    static STYLE_FORMAT_CHARS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn read_date_styles(input: &mut impl Read, date1904: bool) -> io::Result<Vec<u8>> {
    let mut custom = HashMap::new();
    let mut date_styles = Vec::new();
    let mut classified: HashMap<u16, u8> = HashMap::new();
    let mut in_cell_xfs = false;
    let mut body = Vec::new();
    while let Some(typ) = read_type(input)? {
        let len = read_len(input)?;
        let wanted = match typ {
            FMT => (FMT_MIN_BODY..=MAX_CELL_RECORD).contains(&len),
            XF => in_cell_xfs && (XF_MIN_BODY..=MAX_CELL_RECORD).contains(&len),
            _ => false,
        };
        if wanted {
            body.resize(len, 0);
            input
                .read_exact(&mut body)
                .map_err(|_| invalid("truncated styles record"))?;
        } else if io::copy(&mut input.take(len as u64), &mut io::sink())? != len as u64 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        match typ {
            FMT if wanted => {
                let units = u32::from_le_bytes([body[2], body[3], body[4], body[5]]) as usize;
                let text: Vec<u16> = body[6..]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .take(units)
                    .map(|unit| u16::from_le_bytes([unit[0], unit[1]]))
                    .collect();
                let id = u16::from_le_bytes([body[0], body[1]]);
                classified.remove(&id);
                custom.insert(id, String::from_utf16_lossy(&text));
            }
            BEGIN_CELL_XFS => in_cell_xfs = true,
            XF if wanted => {
                let id = u16::from_le_bytes([body[2], body[3]]);
                let flags = *classified.entry(id).or_insert_with(|| {
                    let code = custom.get(&id).map(String::as_str);
                    #[cfg(test)]
                    STYLE_FORMAT_CHARS
                        .with(|chars| chars.set(chars.get() + code.map_or(0, str::len) as u64));
                    let mut flags = 0;
                    if date_like_format(u32::from(id), code) {
                        flags |= DATE_STYLE;
                    }
                    if date1904 && date_only_format(u32::from(id), code) {
                        flags |= EPOCH_STYLE;
                    }
                    flags
                });
                date_styles.push(flags);
            }
            END_CELL_XFS => break,
            _ => {}
        }
    }
    Ok(date_styles)
}

fn normalized_name(name: &[u8]) -> Vec<u8> {
    name.iter()
        .map(|byte| match byte {
            b'\\' => b'/',
            _ => byte.to_ascii_lowercase(),
        })
        .collect()
}

fn is_part<R: Read>(entry: &zip::read::ZipFile<'_, R>, wanted: &str) -> bool {
    normalized_name(entry.name_raw()) == wanted.as_bytes()
}

fn sheet_parts(archive: &mut ZipArchive<BufReader<File>>) -> io::Result<HashSet<Vec<u8>>> {
    let mut parts = HashSet::new();
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(io::Error::other)?;
        if !is_part(&entry, WORKBOOK_RELATIONSHIPS) {
            continue;
        }
        let mut xml = Reader::from_reader(BufReader::new(entry));
        xml.config_mut().check_end_names = false;
        let mut buffer = Vec::new();
        while let Ok(event) = xml.read_event_into(&mut buffer) {
            let (Event::Start(tag) | Event::Empty(tag)) = event else {
                if matches!(event, Event::Eof) {
                    break;
                }
                buffer.clear();
                continue;
            };
            let targets = unchecked_attributes(&tag)
                .flatten()
                .filter(|attribute| attribute.key.as_ref() == "Target");
            for target in targets {
                let Ok(target) = unescape(&target.value) else {
                    continue;
                };
                if SHEET_FOLDERS.contains(&target.split('/').next().unwrap_or_default()) {
                    parts.insert(normalized_name(format!("xl/{target}").as_bytes()));
                }
            }
            buffer.clear();
        }
    }
    Ok(parts)
}

fn is_1904_workbook(archive: &mut ZipArchive<BufReader<File>>) -> io::Result<bool> {
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(io::Error::other)?;
        if is_part(&entry, WORKBOOK) {
            let mut input = BufReader::new(&mut entry);
            while let Some(typ) = read_type(&mut input)? {
                let len = read_len(&mut input)?;
                let mut body = Vec::new();
                (&mut input).take(len as u64).read_to_end(&mut body)?;
                if typ == WB_PROP {
                    return Ok(body.first().is_some_and(|flags| flags & 1 != 0));
                }
            }
        }
    }
    Ok(false)
}

fn date_styles_of(archive: &mut ZipArchive<BufReader<File>>) -> io::Result<Vec<u8>> {
    let date1904 = is_1904_workbook(archive).unwrap_or(false);
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(io::Error::other)?;
        if is_part(&entry, STYLES) {
            return read_date_styles(&mut BufReader::new(&mut entry), date1904);
        }
    }
    Ok(Vec::new())
}

fn is_worksheet_part<R: Read>(
    entry: &zip::read::ZipFile<'_, R>,
    sheets: &HashSet<Vec<u8>>,
) -> bool {
    let name = normalized_name(entry.name_raw());
    sheets.contains(&name) || std::str::from_utf8(&name).is_ok_and(is_worksheet_name)
}

fn is_worksheet_name(name: &str) -> bool {
    name.starts_with(WORKSHEET_PREFIX)
        && name.ends_with(".bin")
        && !name
            .rsplit('/')
            .next()
            .is_some_and(|file| file.starts_with(BINARY_INDEX_PREFIX))
}

enum Failure {
    Io(io::Error),
    Temp(io::Error),
    Refused(Box<IqlebError>),
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Failure::Io(error)
    }
}

const CENTRAL_HEADER: [u8; 4] = *b"PK\x01\x02";
const CENTRAL_HEADER_LEN: usize = 46;
const LOCAL_HEADER_LEN: usize = 30;
const LOCAL_NAME_SLACK: usize = 64;

fn is_consumed_name(name: &[u8]) -> bool {
    let Ok(name) = std::str::from_utf8(name) else {
        return false;
    };
    let name = name.to_ascii_lowercase();
    [WORKBOOK, STYLES, SHARED_STRINGS].contains(&name.as_str()) || is_worksheet_name(&name)
}

#[cfg(test)]
thread_local! {
    static LOCAL_NAME_BYTES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn local_name(file: &mut File, start: u64, limit: usize) -> io::Result<(usize, Vec<u8>)> {
    let mut header = [0u8; LOCAL_HEADER_LEN];
    file.seek(SeekFrom::Start(start))?;
    file.read_exact(&mut header)?;
    let name_len = usize::from(u16::from_le_bytes([header[26], header[27]]));
    let name = BufReader::new(file.take(name_len.min(limit) as u64))
        .bytes()
        .collect::<io::Result<Vec<u8>>>()?;
    #[cfg(test)]
    LOCAL_NAME_BYTES.with(|bytes| bytes.set(bytes.get() + name.len() as u64));
    Ok((name_len, name))
}

fn consumed_names_agree(file: &mut File, start: u64) -> io::Result<bool> {
    let mut seen = HashSet::new();
    let mut position = start;
    let mut header = [0u8; CENTRAL_HEADER_LEN];
    loop {
        file.seek(SeekFrom::Start(position))?;
        match file.read_exact(&mut header) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(true),
            Err(error) => return Err(error),
        }
        if header[..4] != CENTRAL_HEADER {
            return Ok(true);
        }
        let field = |at: usize| usize::from(u16::from_le_bytes([header[at], header[at + 1]]));
        let (name_len, extra_len, comment_len) = (field(28), field(30), field(32));
        let local_start = u64::from(u32::from_le_bytes([
            header[42], header[43], header[44], header[45],
        ]));
        let central = BufReader::new(Read::by_ref(file).take(name_len as u64))
            .bytes()
            .collect::<io::Result<Vec<u8>>>()?;
        position += (CENTRAL_HEADER_LEN + name_len + extra_len + comment_len) as u64;
        let consumed = is_consumed_name(&central);
        if consumed && !seen.insert(central.to_ascii_lowercase()) {
            return Ok(false);
        }
        let (local_len, local) = local_name(file, local_start, name_len + LOCAL_NAME_SLACK)?;
        let local_consumed = local.len() == local_len && is_consumed_name(&local);
        if local != central && (consumed || local_consumed) {
            return Ok(false);
        }
    }
}

fn consumed_parts_intact<R: Read + Seek>(archive: &mut ZipArchive<R>) -> io::Result<bool> {
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(io::Error::other)?;
        let name = entry.name().unwrap_or_default();
        if !entry.is_file()
            || !(name.eq_ignore_ascii_case(WORKBOOK) || name.eq_ignore_ascii_case(STYLES))
        {
            continue;
        }
        match io::copy(&mut entry, &mut io::sink()) {
            Err(error) if error.kind() == io::ErrorKind::InvalidData => return Ok(false),
            result => result?,
        };
    }
    Ok(true)
}

fn package_intact(path: &Path) -> io::Result<bool> {
    let mut archive = crate::shared_archive::open(path).map_err(io::Error::other)?;
    let mut file = File::open(path)?;
    Ok(
        consumed_names_agree(&mut file, archive.central_directory_start())?
            && consumed_parts_intact(&mut archive)?,
    )
}

pub(super) fn package_is_intact(path: &Path) -> bool {
    package_intact(path).unwrap_or(true)
}

fn normalize_io(
    path: &Path,
    memory_budget: u64,
) -> Result<(Option<crate::claim::StagedTemp>, u64), Failure> {
    let mut archive =
        ZipArchive::new(BufReader::new(File::open(path)?)).map_err(io::Error::other)?;
    let lengths = strings::shared_lengths(&mut archive);
    let date_styles = date_styles_of(&mut archive)?;
    let sheets = sheet_parts(&mut archive)?;
    let mut changed = Vec::new();
    let mut damaged = Vec::new();
    let mut charge = TextCharge::new(&lengths);
    let mut spanned = 0u64;
    let mut widest = 0u64;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(io::Error::other)?;
        if is_part(&entry, SHARED_STRINGS) {
            check_shared_strings(&mut entry)?;
            continue;
        }
        if !is_worksheet_part(&entry, &sheets) {
            continue;
        }
        let mut extent = Extent::default();
        let rewritten = match rewrite_sheet(
            &mut entry,
            &mut io::sink(),
            &mut extent,
            &mut charge,
            &date_styles,
        ) {
            Err(error) if is_damaged(&error) => {
                damaged.push(index);
                continue;
            }
            result => result?,
        };
        widest = widest.max(extent.width());
        charge.refuse_if_oversized(
            path,
            &entry.name().unwrap_or_default(),
            widest,
            memory_budget,
        )?;
        spanned = spanned.saturating_add(extent.cells());
        reject_if_legacy_cells_oversized(
            path,
            &entry.name().unwrap_or_default(),
            spanned,
            charge.formula_size(),
            memory_budget,
        )
        .map_err(|error| Failure::Refused(Box::new(error)))?;
        if let Some(column) = extent
            .last_column()
            .filter(|column| u64::from(*column) >= MAX_EXCEL_COLUMNS)
        {
            return Err(Failure::Refused(Box::new(IqlebError::InvalidData {
                path: path.display().to_string(),
                expected: Detail::name("XLSB"),
                detail: Detail::workbook_over_limit(format!(
                    "{} has a cell in column {}, beyond the {} columns a sheet can hold",
                    entry.name().unwrap_or_default(),
                    group_digits(u64::from(column) + 1),
                    group_digits(MAX_EXCEL_COLUMNS)
                )),
            })));
        }
        if rewritten > 0 {
            changed.push(index);
        }
    }
    let size = charge
        .total_size(widest)
        .saturating_add(legacy_span_size(spanned))
        .saturating_add(charge.formula_size());
    if changed.is_empty() && damaged.is_empty() {
        return Ok((None, size));
    }
    stage_normalized(&mut archive, &changed, &damaged, &date_styles)
        .map(|staged| (Some(staged), size))
        .map_err(Failure::Temp)
}

fn stage_normalized(
    archive: &mut ZipArchive<BufReader<File>>,
    changed: &[usize],
    damaged: &[usize],
    date_styles: &[u8],
) -> io::Result<crate::claim::StagedTemp> {
    let normalized = crate::claim::staged_temp()?;
    let mut sink = FirstFailure::uncancellable(crate::claim::open_for_write(&normalized)?);
    let written = write_normalized(archive, changed, damaged, date_styles, &mut sink);
    match sink.take_failure() {
        Some(failure) => Err(failure),
        None => written.map(|()| normalized),
    }
}

#[cfg(test)]
thread_local! {
    static PART_LOOKUP_STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn listed(list: &[usize], cursor: &mut usize, index: usize) -> bool {
    #[cfg(test)]
    PART_LOOKUP_STEPS.with(|steps| steps.set(steps.get() + 1));
    let hit = list.get(*cursor) == Some(&index);
    *cursor += usize::from(hit);
    hit
}

fn write_normalized(
    archive: &mut ZipArchive<BufReader<File>>,
    changed: &[usize],
    damaged: &[usize],
    date_styles: &[u8],
    sink: &mut (impl Write + Seek),
) -> io::Result<()> {
    let mut writer = ZipWriter::new(sink);
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .compression_level(Some(1))
        .large_file(true);
    let (mut next_damaged, mut next_changed) = (0, 0);
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(io::Error::other)?;
        if listed(damaged, &mut next_damaged, index) {
            writer
                .start_file(entry.name().unwrap_or_default(), options)
                .map_err(io::Error::other)?;
        } else if listed(changed, &mut next_changed, index) {
            writer
                .start_file(entry.name().unwrap_or_default(), options)
                .map_err(io::Error::other)?;
            rewrite_sheet(
                &mut entry,
                &mut writer,
                &mut Extent::default(),
                &mut TextCharge::new(&SharedItems::default()),
                date_styles,
            )?;
        } else {
            writer.raw_copy_file(entry).map_err(io::Error::other)?;
        }
    }
    writer.finish().map_err(io::Error::other)?;
    Ok(())
}

pub(super) fn normalize(
    path: &Path,
    budget: &Budget,
) -> Result<Option<crate::claim::StagedTemp>, IqlebError> {
    let (staged, size) =
        normalize_io(path, budget.remaining()).map_err(|failure| match failure {
            Failure::Io(error) => {
                super::calamine_failure(path, CalamineError::Xlsb(XlsbError::Io(error)))
            }
            Failure::Temp(error) => {
                IqlebError::temp_unusable("the workbook's integer cell table", error)
            }
            Failure::Refused(error) => *error,
        })?;
    budget
        .reserve("the .xlsb sheets", size)?
        .keep_charged_for_the_whole_conversion();
    Ok(staged)
}

mod strings;

#[cfg(test)]
mod cell_charge_tests;
#[cfg(test)]
mod charge_tests;
#[cfg(test)]
mod cumulative_tests;
#[cfg(test)]
mod formula_charge_tests;
#[cfg(test)]
mod package_tests;
#[cfg(test)]
mod reader_staging_tests;
#[cfg(test)]
mod reader_work_tests;
#[cfg(test)]
mod rk_tests;
#[cfg(test)]
mod string_tests;

#[cfg(test)]
mod tail_tests;

#[cfg(test)]
mod tests {
    use super::charge_tests::package;
    use super::*;

    const ROW: [u8; 6] = [0x00, 4, 0, 0, 0, 0];
    const FULL_ST: [u8; 14] = [6, 12, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    const SHORT_BOOL_TRUE: [u8; 7] = [0x0F, 5, 0, 0, 0, 0, 1];
    const FULL_BOOL_TRUE: [u8; 11] = [0x04, 9, 0, 0, 0, 0, 0, 0, 0, 0, 1];

    fn sheet(cells: &[&[u8]]) -> Vec<u8> {
        let mut out = BEGIN_SHEET.to_vec();
        out.push(0);
        for cell in cells {
            out.extend_from_slice(cell);
        }
        out.extend([0x92, 0x01, 0x00]);
        out
    }

    fn rewritten(input: &[u8]) -> (u64, Vec<u8>) {
        let mut output = Vec::new();
        let count = rewrite_cells(
            &mut &input[..],
            &mut output,
            &mut Extent::default(),
            &mut TextCharge::new(&SharedItems::default()),
            &[],
        )
        .unwrap();
        (count, output)
    }

    #[test]
    fn a_sheet_without_short_records_is_copied_unchanged_and_counts_nothing() {
        let mut next_column = FULL_BOOL_TRUE;
        next_column[2] = 1;
        let input = sheet(&[&ROW, &FULL_ST, &next_column]);
        assert_eq!(rewritten(&input), (0, input));
    }

    #[test]
    fn a_short_record_becomes_the_full_record_in_the_next_column() {
        let input = sheet(&[&ROW, &FULL_ST, &SHORT_BOOL_TRUE]);
        let mut expected_cell = FULL_BOOL_TRUE;
        expected_cell[2] = 1;
        let expected = sheet(&[&ROW, &FULL_ST, &expected_cell]);
        assert_eq!(rewritten(&input), (1, expected));
    }

    #[test]
    fn only_a_worksheet_part_with_a_short_record_gets_a_normalized_copy() {
        let dir = tempfile::tempdir().unwrap();
        let clean = sheet(&[&ROW, &FULL_ST]);
        let short = sheet(&[&ROW, &SHORT_BOOL_TRUE]);
        let path = package(dir.path(), &[("xl/worksheets/sheet1.bin", clean)]);
        assert!(normalize_io(&path, u64::MAX).ok().unwrap().0.is_none());
        let path = package(dir.path(), &[("xl/worksheets/sheet1.bin", short.clone())]);
        assert!(normalize_io(&path, u64::MAX).ok().unwrap().0.is_some());
        let path = package(dir.path(), &[("xl/extra.bin", short)]);
        assert!(normalize_io(&path, u64::MAX).ok().unwrap().0.is_none());
    }
}
