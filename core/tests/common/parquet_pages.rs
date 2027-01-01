use super::parquet_footer::{footer_range, reframed};
use flate2::Crc;
use parquet::file::metadata::ParquetMetaDataReader;

pub const DATA_PAGE_V1: i64 = 0;
pub const DICTIONARY_PAGE: i64 = 2;
pub const DATA_PAGE_V2: i64 = 3;

fn varint(bytes: &[u8], at: &mut usize) -> u64 {
    let mut value = 0u64;
    let mut shift = 0;
    loop {
        let byte = bytes[*at];
        *at += 1;
        value |= u64::from(byte & 0x7f) << shift;
        shift += 7;
        if byte & 0x80 == 0 {
            return value;
        }
    }
}

fn zigzag(bytes: &[u8], at: &mut usize) -> i64 {
    let raw = varint(bytes, at);
    (raw >> 1) as i64 ^ -((raw & 1) as i64)
}

fn skip(bytes: &[u8], at: &mut usize, kind: u8) {
    match kind {
        1 | 2 => {}
        3 => *at += 1,
        4..=6 => {
            varint(bytes, at);
        }
        7 => *at += 8,
        8 => {
            let length = varint(bytes, at) as usize;
            *at += length;
        }
        12 => skip_struct(bytes, at, &mut |_, _, _| {}),
        other => panic!("type {other}"),
    }
}

fn skip_struct(bytes: &[u8], at: &mut usize, seen: &mut dyn FnMut(i16, u8, usize)) {
    let mut id = 0i16;
    loop {
        let byte = bytes[*at];
        *at += 1;
        if byte == 0 {
            return;
        }
        id += i16::from(byte >> 4);
        let kind = byte & 0x0f;
        let value_at = *at;
        seen(id, kind, value_at);
        skip(bytes, at, kind);
    }
}

struct Page {
    kind: i64,
    header_len: usize,
    body_len: usize,
    after_size: usize,
    uncompressed_at: usize,
    uncompressed_end: usize,
}

fn page_at(bytes: &[u8], start: usize) -> Page {
    let mut kind = 0;
    let mut body_len = 0;
    let mut after_size = 0;
    let mut uncompressed_at = 0;
    let mut uncompressed_end = 0;
    let mut at = start;
    skip_struct(bytes, &mut at, &mut |id, _, value_at| {
        let mut cursor = value_at;
        match id {
            1 => kind = zigzag(bytes, &mut cursor),
            2 => {
                uncompressed_at = value_at;
                zigzag(bytes, &mut cursor);
                uncompressed_end = cursor;
            }
            3 => {
                body_len = zigzag(bytes, &mut cursor) as usize;
                after_size = cursor;
            }
            _ => {}
        }
    });
    Page {
        kind,
        header_len: at - start,
        body_len,
        after_size,
        uncompressed_at,
        uncompressed_end,
    }
}

fn with_crc(header: &[u8], after_size: usize, crc: u32) -> Vec<u8> {
    let zigzagged = ((crc as i32) << 1) ^ ((crc as i32) >> 31);
    let mut value = zigzagged as u32;
    let mut field = vec![0x15];
    while value >= 0x80 {
        field.push((value & 0x7f) as u8 | 0x80);
        value >>= 7;
    }
    field.push(value as u8);
    let mut out = header[..after_size].to_vec();
    out.extend(field);
    out.push(header[after_size] - 0x10);
    out.extend(&header[after_size + 1..]);
    out
}

pub fn with_uncompressed_sizes(bytes: &[u8], mut resized: impl FnMut(i64, i64) -> i64) -> Vec<u8> {
    let footer = footer_range(bytes);
    let metadata = ParquetMetaDataReader::decode_metadata(&bytes[footer]).unwrap();
    let mut out = bytes.to_vec();
    for group in metadata.row_groups() {
        for column in group.columns() {
            let start = column
                .dictionary_page_offset()
                .unwrap_or(column.data_page_offset()) as usize;
            let end = start + column.compressed_size() as usize;
            let mut at = start;
            while at < end {
                let page = page_at(bytes, at);
                let mut cursor = page.uncompressed_at;
                let size = zigzag(bytes, &mut cursor);
                let mut value = {
                    let new = resized(page.kind, size);
                    ((new << 1) ^ (new >> 63)) as u64
                };
                let mut field = Vec::new();
                while value >= 0x80 {
                    field.push((value & 0x7f) as u8 | 0x80);
                    value >>= 7;
                }
                field.push(value as u8);
                assert_eq!(field.len(), page.uncompressed_end - page.uncompressed_at);
                out[page.uncompressed_at..page.uncompressed_end].copy_from_slice(&field);
                at += page.header_len + page.body_len;
            }
        }
    }
    out
}

pub fn with_page_checksums(bytes: &[u8], wrong: impl Fn(i64) -> bool) -> Vec<u8> {
    with_page_crcs(
        bytes,
        |_, kind, real| if wrong(kind) { real ^ 1 } else { real },
    )
}

pub fn with_page_crcs(bytes: &[u8], mut stored: impl FnMut(usize, i64, u32) -> u32) -> Vec<u8> {
    let footer = footer_range(bytes);
    let metadata = ParquetMetaDataReader::decode_metadata(&bytes[footer.clone()]).unwrap();
    let mut out = bytes[..4].to_vec();
    let mut placed = Vec::new();
    for (group_index, group) in metadata.row_groups().iter().enumerate() {
        for column in group.columns() {
            let start = column
                .dictionary_page_offset()
                .unwrap_or(column.data_page_offset()) as usize;
            let end = start + column.compressed_size() as usize;
            let chunk_start = out.len();
            let mut at = start;
            let mut dictionary_at = None;
            let mut data_at = 0;
            while at < end {
                let page = page_at(bytes, at);
                let header = &bytes[at..at + page.header_len];
                let body = &bytes[at + page.header_len..at + page.header_len + page.body_len];
                let mut crc = Crc::new();
                crc.update(body);
                let sum = stored(group_index, page.kind, crc.sum());
                match page.kind {
                    DICTIONARY_PAGE => dictionary_at = Some(out.len()),
                    _ if data_at == 0 => data_at = out.len(),
                    _ => {}
                }
                out.extend(with_crc(header, page.after_size - at, sum));
                out.extend(body);
                at += page.header_len + page.body_len;
            }
            let grown = (out.len() - chunk_start) as i64 - column.compressed_size();
            placed.push((
                data_at as i64,
                dictionary_at.map(|offset| offset as i64),
                column.compressed_size() + grown,
                column.uncompressed_size() + grown,
            ));
        }
    }
    out.extend(&bytes[footer.start..]);
    let mut placed = placed.into_iter();
    reframed(&out, |metadata| {
        let groups = metadata
            .row_groups()
            .iter()
            .map(|group| {
                let columns = group
                    .columns()
                    .iter()
                    .map(|column| {
                        let (data, dictionary, compressed, uncompressed) = placed.next().unwrap();
                        column
                            .clone()
                            .into_builder()
                            .set_data_page_offset(data)
                            .set_dictionary_page_offset(dictionary)
                            .set_total_compressed_size(compressed)
                            .set_total_uncompressed_size(uncompressed)
                            .build()
                            .unwrap()
                    })
                    .collect();
                group
                    .clone()
                    .into_builder()
                    .set_column_metadata(columns)
                    .build()
                    .unwrap()
            })
            .collect();
        parquet::file::metadata::ParquetMetaData::new(metadata.file_metadata().clone(), groups)
    })
}
