pub(super) fn crc32(data: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0u32; 256];
        let mut n = 0;
        while n < 256 {
            let mut crc = n as u32;
            let mut bit = 0;
            while bit < 8 {
                crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
                bit += 1;
            }
            table[n] = crc;
            n += 1;
        }
        table
    };
    !data.iter().fold(!0u32, |crc, &byte| {
        (crc >> 8) ^ TABLE[((crc ^ u32::from(byte)) & 0xff) as usize]
    })
}

struct Bits {
    out: Vec<u8>,
    acc: u64,
    count: u32,
}

impl Bits {
    fn put(&mut self, value: u32, count: u32) {
        self.acc |= u64::from(value) << self.count;
        self.count += count;
        while self.count >= 8 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            self.count -= 8;
        }
    }

    fn code(&mut self, code: u32, length: u32) {
        self.put(code.reverse_bits() >> (32 - length), length);
    }
}

pub(super) fn deflate_zeros(count: usize) -> Vec<u8> {
    let mut bits = Bits {
        out: Vec::new(),
        acc: 0,
        count: 0,
    };
    bits.put(1, 1);
    bits.put(1, 2);
    bits.code(0x30, 8);
    let mut left = count - 1;
    while left >= 258 {
        bits.code(0xC5, 8);
        bits.code(0, 5);
        left -= 258;
    }
    (0..left).for_each(|_| bits.code(0x30, 8));
    bits.code(0, 7);
    bits.put(0, 7);
    bits.out
}

pub(super) fn zlib_zeros(count: usize) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    out.extend(deflate_zeros(count));
    let adler = ((count % 65521) as u32) << 16 | 1;
    out.extend_from_slice(&adler.to_be_bytes());
    out
}

pub(super) fn zstd_blank_lines(blocks: usize) -> Vec<u8> {
    let mut out = vec![0x28, 0xb5, 0x2f, 0xfd, 0x00, 0x38];
    for index in 0..blocks {
        let last = u32::from(index + 1 == blocks);
        let header = last | (1 << 1) | (131_072 << 3);
        out.extend_from_slice(&header.to_le_bytes()[..3]);
        out.push(b'\n');
    }
    out
}

pub(super) fn gzip_blank_lines(matches: usize) -> Vec<u8> {
    let mut bits = Bits {
        out: vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff],
        acc: 0,
        count: 0,
    };
    bits.put(1, 1);
    bits.put(2, 2);
    bits.put(29, 5);
    bits.put(0, 5);
    bits.put(14, 4);
    for length in [0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 2] {
        bits.put(length, 3);
    }
    let mut lengths = [0u8; 287];
    lengths[usize::from(b'\n')] = 2;
    lengths[256] = 2;
    lengths[285] = 1;
    lengths[286] = 1;
    for length in lengths {
        match length {
            0 => bits.code(0, 1),
            1 => bits.code(2, 2),
            _ => bits.code(3, 2),
        }
    }
    bits.code(2, 2);
    (0..matches).for_each(|_| bits.code(0, 2));
    bits.code(3, 2);
    bits.put(0, 7);
    let size = 1 + 258 * matches;
    let mut out = bits.out;
    out.extend_from_slice(&crc32(&vec![b'\n'; size]).to_le_bytes());
    out.extend_from_slice(&(size as u32).to_le_bytes());
    out
}

struct MsbBits {
    out: Vec<u8>,
    acc: u64,
    count: u32,
}

impl MsbBits {
    fn put(&mut self, value: u64, count: u32) {
        self.acc = (self.acc << count) | value;
        self.count += count;
        while self.count >= 8 {
            self.count -= 8;
            self.out.push((self.acc >> self.count) as u8);
        }
        self.acc &= (1 << self.count) - 1;
    }
}

fn bzip2_crc(length: usize, value: u8) -> u32 {
    let mut table = [0u32; 256];
    for (index, slot) in table.iter_mut().enumerate() {
        *slot = (0..8).fold((index as u32) << 24, |crc, _| {
            (crc << 1) ^ (0x04c1_1db7 & (crc >> 31).wrapping_neg())
        });
    }
    !(0..length).fold(!0u32, |crc, _| {
        (crc << 8) ^ table[((crc >> 24) ^ u32::from(value)) as usize]
    })
}

fn bzip2_zero_run(mut length: usize, symbols: &mut Vec<u64>) {
    while length > 0 {
        length -= 1;
        symbols.push((length & 1) as u64);
        length >>= 1;
    }
}

pub(super) fn bzip2_blank_lines(blocks: usize) -> Vec<u8> {
    const RUNS: usize = 179_999;
    let block_crc = bzip2_crc(RUNS * 259, b'\n');
    let mut symbols = vec![2];
    bzip2_zero_run(RUNS - 1, &mut symbols);
    symbols.push(2);
    bzip2_zero_run(4 * RUNS - 1, &mut symbols);
    symbols.push(3);
    let mut bits = MsbBits {
        out: b"BZh9".to_vec(),
        acc: 0,
        count: 0,
    };
    let mut stream_crc = 0u32;
    for _ in 0..blocks {
        stream_crc = stream_crc.rotate_left(1) ^ block_crc;
        bits.put(0x3141_5926_5359, 48);
        bits.put(u64::from(block_crc), 32);
        bits.put(0, 25);
        bits.put(0x8001, 16);
        bits.put(0x0020, 16);
        bits.put(0x0001, 16);
        bits.put(2, 3);
        bits.put(1, 15);
        bits.put(0, 1);
        for _ in 0..2 {
            bits.put(2, 5);
            bits.put(0, 4);
        }
        symbols.iter().for_each(|&symbol| bits.put(symbol, 2));
    }
    bits.put(0x1772_4538_5090, 48);
    bits.put(u64::from(stream_crc), 32);
    bits.put(0, 7);
    bits.out
}

fn with_crc32(mut bytes: Vec<u8>) -> Vec<u8> {
    let crc = crc32(&bytes);
    bytes.extend_from_slice(&crc.to_le_bytes());
    bytes
}

pub(super) fn xz_declaring_dictionary(property: u8) -> Vec<u8> {
    let data = b"a,b\n1,2\n";
    let flags = [0, 1];
    let mut out = vec![0xfd, b'7', b'z', b'X', b'Z', 0];
    out.extend(with_crc32(flags.to_vec()));
    let header = with_crc32(vec![2, 0, 0x21, 1, property, 0, 0, 0]);
    let mut chunk = vec![1, 0, data.len() as u8 - 1];
    chunk.extend_from_slice(data);
    chunk.push(0);
    let unpadded = header.len() + chunk.len() + 4;
    out.extend(header);
    out.extend(chunk);
    out.resize(out.len().next_multiple_of(4), 0);
    out.extend_from_slice(&crc32(data).to_le_bytes());
    let index = with_crc32(vec![0, 1, unpadded as u8, data.len() as u8]);
    let mut footer = (index.len() as u32 / 4 - 1).to_le_bytes().to_vec();
    footer.extend(flags);
    out.extend(index);
    out.extend_from_slice(&crc32(&footer).to_le_bytes());
    out.extend(footer);
    out.extend_from_slice(b"YZ");
    out
}

pub(super) struct Entry {
    name: &'static str,
    deflated: bool,
    data: Vec<u8>,
    crc: u32,
    size: u32,
}

impl Entry {
    pub(super) fn stored(name: &'static str, data: Vec<u8>) -> Entry {
        Entry {
            name,
            deflated: false,
            crc: crc32(&data),
            size: data.len() as u32,
            data,
        }
    }

    pub(super) fn deflated(name: &'static str, data: Vec<u8>, crc: u32, size: u32) -> Entry {
        Entry {
            name,
            deflated: true,
            data,
            crc,
            size,
        }
    }

    pub(super) fn declaring(self, size: u32) -> Entry {
        Entry { size, ..self }
    }
}

pub(super) fn zip(entries: &[Entry]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut directory = Vec::new();
    for entry in entries {
        let offset = out.len() as u32;
        let method = if entry.deflated { 8 } else { 0 };
        let mut fields = Vec::new();
        fields.extend_from_slice(&entry.crc.to_le_bytes());
        fields.extend_from_slice(&(entry.data.len() as u32).to_le_bytes());
        fields.extend_from_slice(&entry.size.to_le_bytes());
        fields.extend_from_slice(&(entry.name.len() as u16).to_le_bytes());
        out.extend_from_slice(&[0x50, 0x4b, 3, 4, 20, 0, 0, 0, method, 0, 0, 0, 0, 0]);
        out.extend_from_slice(&fields);
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(entry.name.as_bytes());
        out.extend_from_slice(&entry.data);
        directory.extend_from_slice(&[0x50, 0x4b, 1, 2, 20, 0, 20, 0, 0, 0, method, 0, 0, 0, 0, 0]);
        directory.extend_from_slice(&fields);
        directory.extend_from_slice(&[0; 12]);
        directory.extend_from_slice(&offset.to_le_bytes());
        directory.extend_from_slice(entry.name.as_bytes());
    }
    let start = out.len() as u32;
    out.extend_from_slice(&directory);
    out.extend_from_slice(&[0x50, 0x4b, 5, 6, 0, 0, 0, 0]);
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(directory.len() as u32).to_le_bytes());
    out.extend_from_slice(&start.to_le_bytes());
    out.extend_from_slice(&[0, 0]);
    out
}

const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;
const WORKBOOK: &str = r#"<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="S" sheetId="1" r:id="rId1"/></sheets></workbook>"#;
const WORKBOOK_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/></Relationships>"#;

fn xlsx_parts(dimension: &str, rows: &str, items: &str) -> Vec<Entry> {
    let sheet = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><dimension ref="{dimension}"/><sheetData>{rows}</sheetData></worksheet>"#
    );
    let strings = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">{items}</sst>"#
    );
    vec![
        Entry::stored("_rels/.rels", RELS.into()),
        Entry::stored("xl/workbook.xml", WORKBOOK.into()),
        Entry::stored("xl/_rels/workbook.xml.rels", WORKBOOK_RELS.into()),
        Entry::stored("xl/worksheets/sheet1.xml", sheet.into_bytes()),
        Entry::stored("xl/sharedStrings.xml", strings.into_bytes()),
    ]
}

pub(super) fn xlsx(dimension: &str, rows: &str, items: &str) -> Vec<u8> {
    zip(&xlsx_parts(dimension, rows, items))
}

fn one_string(text: &str) -> String {
    format!("<si><t>{text}</t></si>")
}

fn first_cell_row(row: u32) -> String {
    format!(r#"<row r="{row}"><c r="A{row}" t="s"><v>0</v></c></row>"#)
}

pub(super) fn xlsx_declared_size_lie() -> Vec<u8> {
    let mut parts = xlsx_parts("A1:A1", &first_cell_row(1), &one_string("x"));
    let strings = parts.pop().expect("shared strings part");
    parts.push(strings.declaring(200 << 20));
    zip(&parts)
}

pub(super) fn xlsx_repeated_shared_text(string_bytes: usize, references: u32) -> Vec<u8> {
    let rows: String = (1..=references).map(first_cell_row).collect();
    xlsx(
        &format!("A1:A{references}"),
        &rows,
        &one_string(&"a".repeat(string_bytes)),
    )
}

pub(super) fn xlsx_shared_text_in_one_row(string_bytes: usize, cells: usize) -> Vec<u8> {
    let header: String = (0..cells).map(|n| format!("<c><v>{n}</v></c>")).collect();
    let cells = r#"<c t="s"><v>0</v></c>"#.repeat(cells);
    xlsx(
        "A1:A1",
        &format!(r#"<row r="1">{header}</row><row r="2">{cells}</row>"#),
        &one_string(&"a".repeat(string_bytes)),
    )
}

pub(super) fn xlsx_far_corners() -> Vec<u8> {
    xlsx(
        "A1:A1",
        r#"<row r="1"><c r="A1"><v>1</v></c></row><row r="1048576"><c r="XFD1048576"><v>1</v></c></row>"#,
        &one_string("x"),
    )
}

pub(super) fn xlsx_sheet_declaring(size: u32) -> Vec<u8> {
    let mut parts = xlsx_parts("A1:A1", &first_cell_row(1), &one_string("x"));
    let sheet = parts.remove(3);
    parts.insert(3, sheet.declaring(size));
    zip(&parts)
}

pub(super) fn xlsx_whole_grid_dimension() -> Vec<u8> {
    xlsx(
        "A1:XFD1048576",
        r#"<row r="1"><c r="A1"><v>1</v></c></row>"#,
        &one_string("x"),
    )
}

pub(super) fn xlsx_legacy_used_range(last_row: u32) -> Vec<u8> {
    let rows = format!(
        r#"<row r="1"><c r="A1"><v>1</v></c></row><row r="{last_row}"><c r="IV{last_row}"><v>1</v></c></row>"#
    );
    let mut parts = xlsx_parts("A1:A1", &rows, &one_string("x"));
    let workbook = WORKBOOK.replace("<sheets>", "").replace("</sheets>", "");
    parts[1] = Entry::stored("xl/workbook.xml", workbook.into());
    zip(&parts)
}

pub(super) fn xlsx_shared_entry(bytes: usize) -> Vec<u8> {
    xlsx("A1:A1", &first_cell_row(1), &one_string(&"a".repeat(bytes)))
}

pub(super) fn xlsx_shared_entries(count: usize) -> Vec<u8> {
    xlsx("A1:A1", &first_cell_row(1), &"<si/>".repeat(count))
}

pub(super) fn xlsx_distinct_shared_strings(count: u32) -> Vec<u8> {
    let items: String = (0..count)
        .map(|n| one_string(&format!("s{n:07}")))
        .collect();
    let rows: String = (0..count)
        .map(|n| format!(r#"<row r="{r}"><c t="s"><v>{n}</v></c></row>"#, r = n + 1))
        .collect();
    xlsx(&format!("A1:A{count}"), &rows, &items)
}

pub(super) fn xlsx_legacy_open(name_bytes: usize, uses: usize) -> Vec<u8> {
    let mut parts = xlsx_parts("A1:A1", &first_cell_row(1), &one_string("x"));
    let workbook = WORKBOOK.replace("<sheets>", "").replace("</sheets>", "");
    let styles = format!(
        r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><fonts><font><name val="{}"/></font></fonts><cellXfs>{}</cellXfs></styleSheet>"#,
        "a".repeat(name_bytes),
        r#"<xf fontId="0"/>"#.repeat(uses)
    );
    parts[1] = Entry::stored("xl/workbook.xml", workbook.into());
    parts.push(Entry::stored("xl/styles.xml", styles.into()));
    zip(&parts)
}

pub(super) fn xlsx_inline_cell(bytes: usize) -> Vec<u8> {
    let row = format!(
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>{}</t></is></c></row>"#,
        "a".repeat(bytes)
    );
    xlsx("A1:A1", &row, &one_string("x"))
}

pub(super) fn xlsx_row_past_the_grid(row: u32) -> Vec<u8> {
    let rows = format!(r#"<row r="{row}"><c r="A{row}"><v>1</v></c></row>"#);
    xlsx("A1:A1", &rows, &one_string("x"))
}

pub(super) fn xlsx_wide_dense_rows(rows: u32, columns: u32) -> Vec<u8> {
    let header: String = (0..columns)
        .map(|n| format!(r#"<c t="inlineStr"><is><t>c{n}</t></is></c>"#))
        .collect();
    let cells = "<c><v>1</v></c>".repeat(columns as usize);
    let body: String = (2..=rows + 1)
        .map(|row| format!(r#"<row r="{row}">{cells}</row>"#))
        .collect();
    xlsx(
        &format!("A1:XFD{}", rows + 1),
        &format!(r#"<row r="1">{header}</row>{body}"#),
        &one_string("x"),
    )
}

const DOCX_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="bin" ContentType="application/octet-stream"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
const DOCX_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
const DOCX_BODY: &str = r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>hello</w:t></w:r></w:p></w:body></w:document>"#;

pub(super) fn docx_with(extra: Vec<Entry>) -> Vec<u8> {
    let mut parts = vec![
        Entry::stored("[Content_Types].xml", DOCX_TYPES.into()),
        Entry::stored("_rels/.rels", DOCX_RELS.into()),
        Entry::stored("word/document.xml", DOCX_BODY.into()),
    ];
    parts.extend(extra);
    zip(&parts)
}

pub(super) fn docx_padded_table(columns: usize, rows: usize) -> Vec<u8> {
    let cell = "<w:tc><w:p/></w:tc>";
    let table = format!(
        "<w:tbl><w:tr>{}</w:tr>{}</w:tbl>",
        cell.repeat(columns),
        format!("<w:tr>{cell}</w:tr>").repeat(rows - 1)
    );
    let body = DOCX_BODY.replace("<w:p>", &format!("{table}<w:p>"));
    zip(&[
        Entry::stored("[Content_Types].xml", DOCX_TYPES.into()),
        Entry::stored("_rels/.rels", DOCX_RELS.into()),
        Entry::stored("word/document.xml", body.into()),
    ])
}

pub(super) fn docx_declared_size_lie() -> Vec<u8> {
    docx_with(vec![
        Entry::stored("word/media/lie.bin", vec![0; 16]).declaring(u32::MAX)
    ])
}

pub(super) fn docx_entry_past_its_ratio() -> Vec<u8> {
    docx_with(vec![
        Entry::stored("word/media/pad.bin", vec![0; 1 << 20]),
        Entry::stored("word/media/lie.bin", vec![0; 16]).declaring(100 << 20),
    ])
}

pub(super) fn docx_expansion_disagrees_with_size() -> Vec<u8> {
    docx_with(vec![Entry::deflated(
        "word/media/short.bin",
        deflate_zeros(1000),
        crc32(&[0; 1000]),
        2000,
    )])
}

pub(super) fn docx_entry_past_the_entry_cap() -> Vec<u8> {
    let size = 300usize << 20;
    docx_with(vec![Entry::deflated(
        "word/media/big.bin",
        deflate_zeros(size),
        0,
        size as u32,
    )])
}

fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = (data.len() as u32).to_be_bytes().to_vec();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut checked = kind.to_vec();
    checked.extend_from_slice(data);
    out.extend_from_slice(&crc32(&checked).to_be_bytes());
    out
}

fn png_header(width: u32, height: u32, color_type: u8) -> Vec<u8> {
    let mut ihdr = width.to_be_bytes().to_vec();
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, color_type, 0, 0, 0]);
    let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    bytes.extend(png_chunk(b"IHDR", &ihdr));
    bytes
}

pub(super) fn png(width: u32, height: u32) -> Vec<u8> {
    png_header(width, height, 2)
}

pub(super) fn png_with_data(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = png_header(width, height, 2);
    bytes.extend(png_chunk(b"IDAT", &zlib_zeros(100)));
    bytes.extend(png_chunk(b"IEND", &[]));
    bytes
}

pub(super) fn png_gray_zeros(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = png_header(width, height, 0);
    let rows = height as usize * (width as usize + 1);
    bytes.extend(png_chunk(b"IDAT", &zlib_zeros(rows)));
    bytes.extend(png_chunk(b"IEND", &[]));
    bytes
}

pub(super) fn gif(width: u16, height: u16) -> Vec<u8> {
    let mut bytes = b"GIF89a".to_vec();
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&height.to_le_bytes());
    bytes.extend_from_slice(&[0x80, 0, 0, 0, 0, 0, 255, 255, 255, 0x2c, 0, 0, 0, 0]);
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&height.to_le_bytes());
    bytes.extend_from_slice(&[0, 2, 2, 0x44, 1, 0, 0x3b]);
    bytes
}

pub(super) fn gif_frames(canvas: u16, frames: usize) -> Vec<u8> {
    let mut bytes = b"GIF89a".to_vec();
    bytes.extend_from_slice(&canvas.to_le_bytes());
    bytes.extend_from_slice(&canvas.to_le_bytes());
    bytes.extend_from_slice(&[0x80, 0, 0, 0, 0, 0, 255, 255, 255]);
    for _ in 0..frames {
        bytes.extend_from_slice(&[0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, 0x44, 1, 0]);
    }
    bytes.push(0x3b);
    bytes
}

pub(super) fn jpeg(width: u16, height: u16) -> Vec<u8> {
    let mut bytes = vec![0xff, 0xd8, 0xff, 0xc0, 0, 17, 8];
    bytes.extend_from_slice(&height.to_be_bytes());
    bytes.extend_from_slice(&width.to_be_bytes());
    bytes.extend_from_slice(&[3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1, 0xff, 0xd9]);
    bytes
}

pub(super) fn tiff(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"II*\0".to_vec();
    bytes.extend_from_slice(&8u32.to_le_bytes());
    let entries: [(u16, u16, u32); 7] = [
        (256, 4, width),
        (257, 4, height),
        (258, 3, 8),
        (262, 3, 1),
        (273, 4, 200),
        (278, 4, height),
        (279, 4, 4),
    ];
    bytes.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for (tag, kind, value) in entries {
        bytes.extend_from_slice(&tag.to_le_bytes());
        bytes.extend_from_slice(&kind.to_le_bytes());
        bytes.extend_from_slice(&1u32.to_le_bytes());
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&[0; 4]);
    bytes.resize(204, 0);
    bytes
}

pub(super) fn bmp(width: i32, height: i32) -> Vec<u8> {
    let mut out = b"BM".to_vec();
    for word in [58u32, 0, 54, 40] {
        out.extend(word.to_le_bytes());
    }
    out.extend(width.to_le_bytes());
    out.extend(height.to_le_bytes());
    out.extend([1, 0, 24, 0]);
    out.resize(58, 0);
    out
}

pub(super) fn webp_lossless(width: u32, height: u32) -> Vec<u8> {
    let mut chunk = vec![0x2f];
    chunk.extend(((width - 1) | (height - 1) << 14 | 1 << 28).to_le_bytes());
    let mut out = b"RIFF".to_vec();
    out.extend((12 + chunk.len() as u32 + 1).to_le_bytes());
    out.extend_from_slice(b"WEBPVP8L");
    out.extend((chunk.len() as u32).to_le_bytes());
    out.extend(chunk);
    out.push(0);
    out
}
