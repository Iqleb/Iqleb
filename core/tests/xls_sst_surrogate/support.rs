use crate::common::options::options_for;
use crate::common::xls_book::container;
pub(crate) use crate::common::xls_book::record;
use crate::xls_short_records::{bof, boundsheet, BIFF5, BIFF8};
use iqleb_core::{convert, OutputFormat};

pub(crate) struct Entry {
    pub(crate) units: Vec<u16>,
    pub(crate) runs: u16,
    pub(crate) extension: usize,
}

pub(crate) fn plain(text: &str) -> Entry {
    Entry {
        units: text.encode_utf16().collect(),
        runs: 0,
        extension: 0,
    }
}

pub(super) fn pack(entries: &[Entry], limit: usize) -> Vec<Vec<u8>> {
    let mut segments = Vec::new();
    let mut current = vec![0u8; 8];
    for entry in entries {
        let head_len = 3 + 2 * usize::from(entry.runs > 0) + 4 * usize::from(entry.extension > 0);
        if current.len() + head_len + 2 > limit {
            segments.push(std::mem::take(&mut current));
        }
        let mut wide = !latin_tail(&entry.units, limit - current.len() - head_len);
        let mut flags = u8::from(wide);
        if entry.runs > 0 {
            flags |= 0x8;
        }
        if entry.extension > 0 {
            flags |= 0x4;
        }
        current.extend((entry.units.len() as u16).to_le_bytes());
        current.push(flags);
        if entry.runs > 0 {
            current.extend(entry.runs.to_le_bytes());
        }
        if entry.extension > 0 {
            current.extend((entry.extension as u32).to_le_bytes());
        }
        let mut index = 0;
        while index < entry.units.len() {
            let width = if wide { 2 } else { 1 };
            let room = (limit - current.len()) / width;
            if room == 0 {
                segments.push(std::mem::take(&mut current));
                wide = !latin_tail(&entry.units[index..], limit - 1);
                current.push(u8::from(wide));
                continue;
            }
            let take = room.min(entry.units.len() - index);
            for unit in &entry.units[index..index + take] {
                if wide {
                    current.extend(unit.to_le_bytes());
                } else {
                    current.push(*unit as u8);
                }
            }
            index += take;
        }
        for _ in 0..entry.runs {
            if current.len() + 4 > limit {
                segments.push(std::mem::take(&mut current));
            }
            current.extend([1, 0, 0, 0]);
        }
        let mut left = entry.extension;
        while left > 0 {
            if current.len() == limit {
                segments.push(std::mem::take(&mut current));
            }
            let take = left.min(limit - current.len());
            current.extend(std::iter::repeat_n(0x5A, take));
            left -= take;
        }
    }
    segments.push(current);
    segments
}

pub(super) fn latin_tail(units: &[u16], limit: usize) -> bool {
    units.iter().take(limit).all(|unit| *unit < 0x100)
}

fn full_bof(kind: u16) -> Vec<u8> {
    let mut data = vec![0x00, 0x06];
    data.extend(kind.to_le_bytes());
    data.extend([0; 12]);
    record(0x0809, &data)
}

pub(crate) fn workbook(entries: &[Entry], limit: usize, codepage: Option<u16>) -> Vec<u8> {
    let mut sst = Vec::new();
    for (index, segment) in pack(entries, limit).iter().enumerate() {
        let mut data = segment.clone();
        if index == 0 {
            data[..4].copy_from_slice(&(entries.len() as u32).to_le_bytes());
            data[4..8].copy_from_slice(&(entries.len() as u32).to_le_bytes());
        }
        sst.extend(record(if index == 0 { 0x00FC } else { 0x003C }, &data));
    }
    let mut globals = full_bof(0x0005);
    let codepage_record = codepage.map_or(Vec::new(), |value| record(0x0042, &value.to_le_bytes()));
    let globals_len = globals.len() + codepage_record.len() + 13 + sst.len() + 4;
    globals.extend(&codepage_record);
    globals.extend(boundsheet(BIFF8, globals_len));
    globals.extend(sst);
    globals.extend(record(0x000A, &[]));
    let mut body = full_bof(0x0010);
    let mut dimensions = 0u32.to_le_bytes().to_vec();
    dimensions.extend((entries.len() as u32).to_le_bytes());
    dimensions.extend([0, 0, 1, 0, 0, 0]);
    body.extend(record(0x0200, &dimensions));
    for index in 0..entries.len() {
        let mut data = (index as u16).to_le_bytes().to_vec();
        data.extend([0, 0, 0, 0]);
        data.extend((index as u32).to_le_bytes());
        body.extend(record(0x00FD, &data));
    }
    body.extend(record(0x000A, &[]));
    globals.extend(body);
    globals.resize(globals.len().max(4096), 0);
    globals
}

pub(crate) fn directory_entry(name: &str, kind: u8, start: u32, size: u32) -> Vec<u8> {
    let mut bytes = vec![0u8; 128];
    for (index, unit) in name.encode_utf16().enumerate() {
        bytes[index * 2..index * 2 + 2].copy_from_slice(&unit.to_le_bytes());
    }
    bytes[64..66].copy_from_slice(&(((name.len() + 1) * 2) as u16).to_le_bytes());
    bytes[66] = kind;
    bytes[68..76].copy_from_slice(&[0xFF; 8]);
    bytes[76..80].copy_from_slice(&[0xFF; 4]);
    bytes[116..120].copy_from_slice(&start.to_le_bytes());
    bytes[120..124].copy_from_slice(&size.to_le_bytes());
    bytes
}

pub(super) fn mini_compound(stream: &[u8]) -> Vec<u8> {
    let minis = stream.len().div_ceil(64);
    let container_sectors = (minis * 64).div_ceil(512);
    let mut header = vec![0u8; 512];
    header[..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    header[24..26].copy_from_slice(&0x3Eu16.to_le_bytes());
    header[26..28].copy_from_slice(&3u16.to_le_bytes());
    header[28..30].copy_from_slice(&0xFFFEu16.to_le_bytes());
    header[30..32].copy_from_slice(&9u16.to_le_bytes());
    header[32..34].copy_from_slice(&6u16.to_le_bytes());
    header[44..48].copy_from_slice(&1u32.to_le_bytes());
    header[48..52].copy_from_slice(&1u32.to_le_bytes());
    header[56..60].copy_from_slice(&4096u32.to_le_bytes());
    header[60..64].copy_from_slice(&2u32.to_le_bytes());
    header[64..68].copy_from_slice(&1u32.to_le_bytes());
    header[68..72].copy_from_slice(&0xFFFF_FFFEu32.to_le_bytes());
    header[76..80].copy_from_slice(&0u32.to_le_bytes());
    header[80..512].fill(0xFF);
    let mut fat = vec![0xFF_u8; 512];
    let mut set = |sector: usize, next: u32| {
        fat[sector * 4..sector * 4 + 4].copy_from_slice(&next.to_le_bytes());
    };
    set(0, 0xFFFF_FFFD);
    set(1, 0xFFFF_FFFE);
    set(2, 0xFFFF_FFFE);
    for sector in 3..3 + container_sectors {
        set(
            sector,
            if sector + 1 == 3 + container_sectors {
                0xFFFF_FFFE
            } else {
                sector as u32 + 1
            },
        );
    }
    let mut mini_fat = vec![0xFF_u8; 512];
    for mini in 0..minis {
        let next = if mini + 1 == minis {
            0xFFFF_FFFE
        } else {
            mini as u32 + 1
        };
        mini_fat[mini * 4..mini * 4 + 4].copy_from_slice(&next.to_le_bytes());
    }
    let mut directory = directory_entry("Root Entry", 5, 3, (minis * 64) as u32);
    directory.extend(directory_entry("Workbook", 2, 0, stream.len() as u32));
    directory.resize(512, 0);
    let mut container = stream.to_vec();
    container.resize(container_sectors * 512, 0);
    [header, fat, directory, mini_fat, container].concat()
}

pub(crate) fn converted(book: &[u8], to: OutputFormat) -> Result<String, String> {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("book.xls");
    std::fs::write(&input, book).unwrap();
    let output = dir.path().join("book.out");
    convert(&input, &output, &options_for(to), |_| {}).map_err(|error| error.to_string())?;
    Ok(std::fs::read_to_string(output).unwrap())
}

pub(crate) fn text_column(book: &[u8]) -> Result<Vec<String>, String> {
    Ok(converted(book, OutputFormat::Jsonl)?
        .lines()
        .map(|line| {
            let row: serde_json::Value = serde_json::from_str(line).unwrap();
            row["text"].as_str().unwrap_or_default().to_owned()
        })
        .collect())
}

pub(super) fn read_back(entries: &[Entry], limit: usize, codepage: Option<u16>) -> Vec<String> {
    let mut all = vec![plain("text")];
    all.extend(entries.iter().map(|entry| Entry {
        units: entry.units.clone(),
        runs: entry.runs,
        extension: entry.extension,
    }));
    text_column(&container(&workbook(&all, limit, codepage)))
        .unwrap_or_else(|error| panic!("limit {limit}: {error}"))
}

pub(crate) fn assert_round_trip(entries: &[Entry], limits: std::ops::Range<usize>) {
    let expected: Vec<String> = entries
        .iter()
        .map(|entry| String::from_utf16(&entry.units).unwrap())
        .collect();
    for limit in limits {
        assert_eq!(read_back(entries, limit, None), expected, "limit {limit}");
    }
}

pub(crate) fn biff5_workbook(codepage: u16, texts: &[&[u8]]) -> Vec<u8> {
    let codepage_record = record(0x0042, &codepage.to_le_bytes());
    let globals_len = bof(BIFF5, 5).len() + codepage_record.len() + boundsheet(BIFF5, 0).len() + 4;
    let mut stream = bof(BIFF5, 5);
    stream.extend(codepage_record);
    stream.extend(boundsheet(BIFF5, globals_len));
    stream.extend(record(0x000A, &[]));
    stream.extend(bof(BIFF5, 0x10));
    let mut dimensions = 0u16.to_le_bytes().to_vec();
    dimensions.extend((texts.len() as u16 + 1).to_le_bytes());
    dimensions.extend([0, 0, 1, 0, 0, 0]);
    stream.extend(record(0x0200, &dimensions));
    for (row, text) in std::iter::once(&&b"text"[..]).chain(texts).enumerate() {
        let mut data = (row as u16).to_le_bytes().to_vec();
        data.extend([0, 0, 0, 0]);
        data.extend((text.len() as u16).to_le_bytes());
        data.extend(*text);
        stream.extend(record(0x0204, &data));
    }
    stream.extend(record(0x000A, &[]));
    stream
}

pub(super) fn padded_compound(stream: &[u8]) -> Vec<u8> {
    let mut padded = stream.to_vec();
    padded.resize(padded.len().max(4096), 0);
    container(&padded)
}

pub(super) type Container = fn(&[u8]) -> Vec<u8>;

pub(super) const CONTAINERS: [Container; 2] = [padded_compound, mini_compound];

pub(super) fn format_record(index: u16, code: &str) -> Vec<u8> {
    let mut data = index.to_le_bytes().to_vec();
    data.extend((code.len() as u16).to_le_bytes());
    data.push(0);
    data.extend(code.bytes());
    record(0x041E, &data)
}

pub(super) fn xf_record(index: u16) -> Vec<u8> {
    let mut data = vec![0, 0];
    data.extend(index.to_le_bytes());
    data.extend([0; 16]);
    record(0x00E0, &data)
}

pub(super) struct FormatBook<'a> {
    pub(super) formats: Vec<Vec<u8>>,
    pub(super) xfs: Vec<Vec<u8>>,
    pub(super) cells: &'a [(f64, usize)],
    pub(super) date1904: bool,
}

impl FormatBook<'_> {
    pub(super) fn stream(&self) -> Vec<u8> {
        let mut globals = full_bof(0x0005);
        globals.extend(record(0x0022, &u16::from(self.date1904).to_le_bytes()));
        globals.extend(self.formats.concat());
        globals.extend(self.xfs.concat());
        let length = globals.len() + boundsheet(BIFF8, 0).len() + 4;
        globals.extend(boundsheet(BIFF8, length));
        globals.extend(record(0x000A, &[]));
        let mut sheet = full_bof(0x0010);
        let mut dimensions = 0u32.to_le_bytes().to_vec();
        dimensions.extend((self.cells.len() as u32 + 1).to_le_bytes());
        dimensions.extend([0, 0, 1, 0, 0, 0]);
        sheet.extend(record(0x0200, &dimensions));
        sheet.extend(record(0x0204, &[0, 0, 0, 0, 0, 0, 1, 0, 0, b'd']));
        for (row, (value, xf)) in self.cells.iter().enumerate() {
            let mut data = (row as u16 + 1).to_le_bytes().to_vec();
            data.extend([0, 0]);
            data.extend((*xf as u16).to_le_bytes());
            data.extend(value.to_le_bytes());
            sheet.extend(record(0x0203, &data));
        }
        sheet.extend(record(0x000A, &[]));
        globals.extend(sheet);
        globals
    }
}

pub(super) fn convert_format_book(
    container: Container,
    book: &FormatBook<'_>,
) -> Result<Vec<String>, String> {
    Ok(converted(&container(&book.stream()), OutputFormat::Csv)?
        .lines()
        .skip(1)
        .map(String::from)
        .collect())
}
