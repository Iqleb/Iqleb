use super::*;

fn record(kind: u16, body: &[u8]) -> Vec<u8> {
    let mut bytes = kind.to_le_bytes().to_vec();
    bytes.extend((body.len() as u16).to_le_bytes());
    bytes.extend(body);
    bytes
}

fn bof(kind: u16) -> Vec<u8> {
    let mut body = Vec::new();
    for word in [0x0600u16, kind, 0x0DBB, 0x07CC] {
        body.extend(word.to_le_bytes());
    }
    body.extend(0x41u32.to_le_bytes());
    body.extend(6u32.to_le_bytes());
    record(0x0809, &body)
}

fn bound_sheet(name: &str, offset: u32) -> Vec<u8> {
    let mut body = offset.to_le_bytes().to_vec();
    body.extend([0, 0, name.len() as u8, 0]);
    body.extend(name.as_bytes());
    record(0x0085, &body)
}

fn sheet_stream(value: f64) -> Vec<u8> {
    let mut dimensions = Vec::new();
    for word in [0u32, 1] {
        dimensions.extend(word.to_le_bytes());
    }
    for word in [0u16, 1, 0] {
        dimensions.extend(word.to_le_bytes());
    }
    let mut number = vec![0u8; 6];
    number[4..6].copy_from_slice(&15u16.to_le_bytes());
    number.extend(value.to_le_bytes());
    [
        bof(0x10),
        record(0x0200, &dimensions),
        record(0x0203, &number),
        record(0x000A, &[]),
    ]
    .concat()
}

fn workbook_stream(count: usize) -> Vec<u8> {
    let names: Vec<String> = (0..count).map(|i| format!("S{i}")).collect();
    let globals_len = bof(5).len()
        + names
            .iter()
            .map(|name| bound_sheet(name, 0).len())
            .sum::<usize>()
        + 4;
    let sheets: Vec<Vec<u8>> = (0..count).map(|i| sheet_stream(i as f64 + 1.0)).collect();
    let mut offset = globals_len as u32;
    let mut bytes = bof(5);
    for (name, sheet) in names.iter().zip(&sheets) {
        bytes.extend(bound_sheet(name, offset));
        offset += sheet.len() as u32;
    }
    bytes.extend(record(0x000A, &[]));
    bytes.extend(sheets.concat());
    bytes.resize(bytes.len().max(4096), 0);
    bytes
}

fn directory_entry(name: &str, kind: u8, child: u32, start: u32, size: u32) -> Vec<u8> {
    let mut entry = vec![0u8; 128];
    let units: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
    entry[..units.len()].copy_from_slice(&units);
    entry[64..66].copy_from_slice(&(units.len() as u16 + 2).to_le_bytes());
    entry[66] = kind;
    entry[67] = 1;
    entry[68..76].fill(0xFF);
    entry[76..80].copy_from_slice(&child.to_le_bytes());
    entry[116..120].copy_from_slice(&start.to_le_bytes());
    entry[120..124].copy_from_slice(&size.to_le_bytes());
    entry
}

fn compound(mut stream: Vec<u8>) -> Vec<u8> {
    let size = stream.len() as u32;
    let sectors = stream.len().div_ceil(512);
    stream.resize(sectors * 512, 0);
    let mut fat_sectors = 1;
    while fat_sectors * 128 < sectors + 1 + fat_sectors {
        fat_sectors += 1;
    }
    let directory = fat_sectors as u32;
    let first = directory + 1;
    let mut fat = vec![0xFFFF_FFFDu32; fat_sectors];
    fat.push(0xFFFF_FFFE);
    fat.extend((0..sectors as u32 - 1).map(|i| first + 1 + i));
    fat.push(0xFFFF_FFFE);
    fat.resize(fat_sectors * 128, 0xFFFF_FFFF);
    let mut header = vec![0u8; 512];
    header[..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    for (at, value) in [(24, 0x3Eu16), (26, 3), (28, 0xFFFE), (30, 9), (32, 6)] {
        header[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }
    for (at, value) in [
        (44, fat_sectors as u32),
        (48, directory),
        (56, 4096),
        (60, 0xFFFF_FFFE),
        (68, 0xFFFF_FFFE),
    ] {
        header[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    for i in 0..109 {
        let id = if i < fat_sectors { i as u32 } else { u32::MAX };
        header[76 + i * 4..80 + i * 4].copy_from_slice(&id.to_le_bytes());
    }
    let mut entries = directory_entry("Root Entry", 5, 1, 0xFFFF_FFFE, 0);
    entries.extend(directory_entry("Workbook", 2, u32::MAX, first, size));
    entries.resize(512, 0);
    let mut bytes = header;
    bytes.extend(fat.iter().flat_map(|id| id.to_le_bytes()));
    bytes.extend(entries);
    bytes.extend(stream);
    bytes
}

fn index_opens_of(path: &Path) -> usize {
    count_in(&crate::read::excel::INDEX_OPENS, path)
}

fn opens_for_sheet_jobs(sheets: usize, shared: bool) -> usize {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xls");
    std::fs::write(&path, compound(workbook_stream(sheets))).unwrap();
    let _shared = shared.then(|| {
        let mut shared = share_archives(&[]);
        shared.share_workbooks(std::slice::from_ref(&path));
        shared
    });
    for index in 0..sheets {
        open_sheet(&path, InputFormat::Xls, SheetSelector::Index(index))
            .unwrap_or_else(|error| panic!("sheet {index}: {error}"));
    }
    index_opens_of(&path)
}

#[test]
fn a_shared_xls_workbook_indexes_its_sheets_once_however_many_there_are() {
    for sheets in [1, 8, 32] {
        assert_eq!(opens_for_sheet_jobs(sheets, true), 1, "{sheets} sheets");
    }
}

#[test]
fn an_unshared_xls_workbook_is_indexed_per_sheet_job() {
    for sheets in [2, 8] {
        assert_eq!(opens_for_sheet_jobs(sheets, false), sheets);
    }
}
