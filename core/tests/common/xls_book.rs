use std::path::{Path, PathBuf};

const END: u32 = 0xFFFF_FFFE;
const FREE: u32 = 0xFFFF_FFFF;
const FAT: u32 = 0xFFFF_FFFD;
const DIFAT: u32 = 0xFFFF_FFFC;
const RECORD_LIMIT: usize = 8224;

pub fn record(kind: u16, body: &[u8]) -> Vec<u8> {
    let mut bytes = kind.to_le_bytes().to_vec();
    bytes.extend((body.len() as u16).to_le_bytes());
    bytes.extend(body);
    bytes
}

fn bof(kind: u16) -> Vec<u8> {
    let mut body = vec![0, 6];
    body.extend(kind.to_le_bytes());
    body.extend([0xBB, 0x0D, 0xCC, 0x07, 0, 0, 0, 0, 6, 0, 0, 0]);
    record(0x0809, &body)
}

fn shared_strings(text: &str) -> Vec<u8> {
    let wide = text.chars().any(|c| c as u32 > 0xFF);
    let width = 1 + usize::from(wide);
    let units: Vec<u8> = if wide {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    } else {
        text.chars().map(|c| c as u8).collect()
    };
    let mut head = vec![1, 1, 0, 0, 1, 1, 0, 0];
    for column in 0..256 {
        let header = format!("h{column}");
        head.extend((header.len() as u16).to_le_bytes());
        head.push(0);
        head.extend(header.as_bytes());
    }
    head.extend((units.len() as u16 / width as u16).to_le_bytes());
    head.push(u8::from(wide));
    let first = (RECORD_LIMIT - head.len()) / width * width;
    let first = first.min(units.len());
    head.extend(&units[..first]);
    let mut bytes = record(0x00FC, &head);
    for chunk in units[first..].chunks((RECORD_LIMIT - 1) / width * width) {
        let mut body = vec![u8::from(wide)];
        body.extend(chunk);
        bytes.extend(record(0x003C, &body));
    }
    bytes
}

fn worksheet(cells: u32, label: impl Fn(u32) -> u32) -> Vec<u8> {
    let rows = cells.div_ceil(256);
    let mut dimensions = 0u32.to_le_bytes().to_vec();
    dimensions.extend(rows.to_le_bytes());
    dimensions.extend([0, 0]);
    dimensions.extend(256u16.min(cells as u16).max(1).to_le_bytes());
    dimensions.extend([0, 0]);
    let mut bytes = bof(0x0010);
    bytes.extend(record(0x0200, &dimensions));
    for cell in 0..cells {
        let mut body = ((cell / 256) as u16).to_le_bytes().to_vec();
        body.extend(((cell % 256) as u16).to_le_bytes());
        body.extend([0, 0]);
        body.extend(label(cell).to_le_bytes());
        bytes.extend(record(0x00FD, &body));
    }
    bytes.extend(record(0x000A, &[]));
    bytes
}

fn bound_sheet(name: &str, offset: usize) -> Vec<u8> {
    let mut body = (offset as u32).to_le_bytes().to_vec();
    body.extend([0, 0, name.len() as u8, 0]);
    body.extend(name.as_bytes());
    record(0x0085, &body)
}

fn workbook_stream(tables: &[&str], cells: u32, names: &[String]) -> Vec<u8> {
    let globals = |offset: usize| {
        let mut bytes = bof(0x0005);
        bytes.extend(record(0x0042, &1200u16.to_le_bytes()));
        for name in names {
            bytes.extend(bound_sheet(name, offset));
        }
        for text in tables {
            bytes.extend(shared_strings(text));
        }
        bytes.extend(record(0x000A, &[]));
        bytes
    };
    let mut stream = globals(globals(0).len());
    stream.extend(worksheet(cells, |cell| cell.min(256)));
    stream
}

fn directory_entry(name: &str, kind: u8, child: u32, start: u32, size: u32) -> Vec<u8> {
    let mut entry = vec![0u8; 128];
    for (index, unit) in name.encode_utf16().enumerate() {
        entry[index * 2..index * 2 + 2].copy_from_slice(&unit.to_le_bytes());
    }
    entry[64..66].copy_from_slice(&((name.len() as u16 + 1) * 2).to_le_bytes());
    entry[66] = kind;
    entry[67] = 1;
    entry[68..72].copy_from_slice(&FREE.to_le_bytes());
    entry[72..76].copy_from_slice(&FREE.to_le_bytes());
    entry[76..80].copy_from_slice(&child.to_le_bytes());
    entry[116..120].copy_from_slice(&start.to_le_bytes());
    entry[120..124].copy_from_slice(&size.to_le_bytes());
    entry
}

pub fn container(stream: &[u8]) -> Vec<u8> {
    named_container("Workbook", stream)
}

pub fn named_container(name: &str, stream: &[u8]) -> Vec<u8> {
    assert!(
        stream.len() >= 4096,
        "a short stream would need a mini stream"
    );
    let data = stream.len().div_ceil(512) as u32;
    let difat_for = |fat: u32| fat.saturating_sub(109).div_ceil(127);
    let mut fat_sectors = 1u32;
    while fat_sectors * 128 < fat_sectors + difat_for(fat_sectors) + 1 + data {
        fat_sectors += 1;
    }
    let difat_sectors = difat_for(fat_sectors);
    let directory = fat_sectors + difat_sectors;
    let first_data = directory + 1;
    let mut header = vec![0u8; 512];
    header[..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    header[24..26].copy_from_slice(&0x3Eu16.to_le_bytes());
    header[26..28].copy_from_slice(&3u16.to_le_bytes());
    header[28..30].copy_from_slice(&0xFFFEu16.to_le_bytes());
    header[30..32].copy_from_slice(&9u16.to_le_bytes());
    header[32..34].copy_from_slice(&6u16.to_le_bytes());
    header[44..48].copy_from_slice(&fat_sectors.to_le_bytes());
    header[48..52].copy_from_slice(&directory.to_le_bytes());
    header[56..60].copy_from_slice(&4096u32.to_le_bytes());
    header[60..64].copy_from_slice(&END.to_le_bytes());
    let first_difat = if difat_sectors == 0 { END } else { fat_sectors };
    header[68..72].copy_from_slice(&first_difat.to_le_bytes());
    header[72..76].copy_from_slice(&difat_sectors.to_le_bytes());
    for slot in 0..109u32 {
        let id = if slot < fat_sectors { slot } else { FREE };
        let at = 76 + slot as usize * 4;
        header[at..at + 4].copy_from_slice(&id.to_le_bytes());
    }
    let mut fat = vec![FREE; fat_sectors as usize * 128];
    fat[..fat_sectors as usize].fill(FAT);
    fat[fat_sectors as usize..directory as usize].fill(DIFAT);
    fat[directory as usize] = END;
    for sector in first_data..first_data + data {
        fat[sector as usize] = if sector + 1 == first_data + data {
            END
        } else {
            sector + 1
        };
    }
    let mut bytes = header;
    bytes.extend(fat.iter().flat_map(|entry| entry.to_le_bytes()));
    for index in 0..difat_sectors {
        let mut sector = vec![FREE; 128];
        for slot in 0..127u32 {
            let id = 109 + index * 127 + slot;
            if id < fat_sectors {
                sector[slot as usize] = id;
            }
        }
        sector[127] = if index + 1 < difat_sectors {
            fat_sectors + index + 1
        } else {
            END
        };
        bytes.extend(sector.iter().flat_map(|entry| entry.to_le_bytes()));
    }
    bytes.extend(directory_entry("Root Entry", 5, 1, END, 0));
    bytes.extend(directory_entry(
        name,
        2,
        FREE,
        first_data,
        stream.len() as u32,
    ));
    bytes.extend(vec![0u8; 256]);
    bytes.extend(stream);
    bytes.resize(512 * (1 + first_data + data) as usize, 0);
    bytes
}

pub fn write_xls_book(
    dir: &Path,
    name: &str,
    tables: &[&str],
    cells: u32,
    names: &[String],
) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, container(&workbook_stream(tables, cells, names))).expect("write xls");
    path
}

pub fn write_xls(dir: &Path, name: &str, text: &str, cells: u32, sheets: usize) -> PathBuf {
    let names: Vec<String> = (0..sheets).map(|index| format!("s{index}")).collect();
    write_xls_book(dir, name, &[text], cells, &names)
}

pub fn xls_record(kind: u16, body: &[u8]) -> Vec<u8> {
    record(kind, body)
}

pub fn write_xls_sheets(dir: &Path, name: &str, sheets: &[(&str, Vec<u8>)]) -> PathBuf {
    write_xls_sheets_with(dir, name, &[], sheets)
}

pub fn sst_table(strings: &[String]) -> Vec<u8> {
    let count = (strings.len() as u32).to_le_bytes();
    let mut chunks: Vec<Vec<u8>> = Vec::new();
    let mut current = [count, count].concat();
    for text in strings {
        let mut entry = (text.len() as u16).to_le_bytes().to_vec();
        entry.push(0);
        entry.extend(text.as_bytes());
        if current.len() + entry.len() > RECORD_LIMIT {
            chunks.push(std::mem::take(&mut current));
        }
        current.extend(entry);
    }
    chunks.push(current);
    chunks
        .iter()
        .enumerate()
        .flat_map(|(index, chunk)| record(if index == 0 { 0x00FC } else { 0x003C }, chunk))
        .collect()
}

pub fn write_xls_sheets_with(
    dir: &Path,
    name: &str,
    globals_extra: &[u8],
    sheets: &[(&str, Vec<u8>)],
) -> PathBuf {
    let globals = |offsets: &[usize]| {
        let mut bytes = bof(0x0005);
        bytes.extend(record(0x0042, &1200u16.to_le_bytes()));
        for ((sheet, _), offset) in sheets.iter().zip(offsets) {
            bytes.extend(bound_sheet(sheet, *offset));
        }
        bytes.extend(globals_extra);
        bytes.extend(record(0x000A, &[]));
        bytes
    };
    let bodies: Vec<Vec<u8>> = sheets
        .iter()
        .map(|(_, records)| {
            let mut bytes = bof(0x0010);
            bytes.extend(records);
            bytes.extend(record(0x000A, &[]));
            bytes
        })
        .collect();
    let mut offsets = Vec::new();
    let mut at = globals(&vec![0; sheets.len()]).len();
    for body in &bodies {
        offsets.push(at);
        at += body.len();
    }
    let mut stream = globals(&offsets);
    stream.extend(bodies.concat());
    stream.resize(stream.len().max(4096), 0);
    let path = dir.join(name);
    std::fs::write(&path, container(&stream)).expect("write xls");
    path
}

pub fn sst_record(text: &str) -> Vec<u8> {
    let mut body = vec![1, 0, 0, 0, 1, 0, 0, 0];
    body.extend((text.len() as u16).to_le_bytes());
    body.push(0);
    body.extend(text.as_bytes());
    record(0x00FC, &body)
}

pub fn write_xls_runs(
    dir: &Path,
    name: &str,
    sheet_name: &str,
    runs: &[(Vec<u8>, usize, &[u8])],
) -> PathBuf {
    let globals = |offset: usize| {
        let mut bytes = bof(0x0005);
        bytes.extend(record(0x0042, &1200u16.to_le_bytes()));
        bytes.extend(bound_sheet(sheet_name, offset));
        bytes.extend(record(0x01C0, &[0; 4096]));
        for (first, count, piece) in runs {
            bytes.extend(first);
            for _ in 0..*count {
                bytes.extend(record(0x003C, piece));
            }
        }
        bytes.extend(record(0x000A, &[]));
        bytes
    };
    let mut stream = globals(globals(0).len());
    stream.extend(worksheet(1, |_| 0));
    let path = dir.join(name);
    std::fs::write(&path, container(&stream)).expect("write xls");
    path
}
