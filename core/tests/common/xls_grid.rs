use super::xls_book::xls_record;

pub const COLUMNS: u16 = 200;

pub type Cell = fn(u16, u16) -> Vec<u8>;

pub fn position(row: u16, column: u16) -> Vec<u8> {
    [row.to_le_bytes(), column.to_le_bytes(), [0, 0]].concat()
}

pub fn header(column: u16) -> Vec<u8> {
    let text = format!("h{column}");
    let body = [
        position(0, column),
        (text.len() as u16).to_le_bytes().to_vec(),
        vec![0],
        text.into_bytes(),
    ]
    .concat();
    xls_record(0x0204, &body)
}

pub fn cell_record(kind: u16, row: u16, column: u16, tail: &[u8]) -> Vec<u8> {
    let [kind_low, kind_high] = kind.to_le_bytes();
    let [row_low, row_high] = row.to_le_bytes();
    let [column_low, column_high] = column.to_le_bytes();
    let length = 6 + tail.len() as u8;
    let mut record = Vec::with_capacity(10 + tail.len());
    record.extend_from_slice(&[
        kind_low,
        kind_high,
        length,
        0,
        row_low,
        row_high,
        column_low,
        column_high,
        0,
        0,
    ]);
    record.extend_from_slice(tail);
    record
}

pub fn text(row: u16, column: u16) -> Vec<u8> {
    cell_record(0x0204, row, column, b"\x14\0\0xxxxxxxxxxxxxxxxxxxx")
}

pub fn number(row: u16, column: u16) -> Vec<u8> {
    cell_record(0x0203, row, column, &[0; 8])
}

pub fn xls_records(rows: u32, cell: Cell) -> Vec<u8> {
    let dimensions = [
        0u32.to_le_bytes().to_vec(),
        rows.to_le_bytes().to_vec(),
        0u16.to_le_bytes().to_vec(),
        COLUMNS.to_le_bytes().to_vec(),
        vec![0, 0],
    ]
    .concat();
    let mut records = xls_record(0x0200, &dimensions);
    records.extend((0..COLUMNS).flat_map(header).collect::<Vec<u8>>());
    for row in 1..rows as u16 {
        for column in 0..COLUMNS {
            records.extend_from_slice(&cell(row, column));
        }
    }
    records
}
