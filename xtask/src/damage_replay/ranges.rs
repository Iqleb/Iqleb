pub(super) struct ValueRange {
    pub(super) first: usize,
    pub(super) last: usize,
    pub(super) reason: &'static str,
}

pub(super) fn push(
    found: &mut Vec<ValueRange>,
    start: usize,
    len: usize,
    total: usize,
    reason: &'static str,
) {
    let end = start.saturating_add(len).min(total);
    if start < end {
        found.push(ValueRange {
            first: start,
            last: end - 1,
            reason,
        });
    }
}

pub(super) fn uint(bytes: &[u8], at: usize, width: usize, big_endian: bool) -> Option<u64> {
    let field = bytes.get(at..at.checked_add(width)?)?;
    Some(if big_endian {
        field.iter().fold(0, |sum, b| (sum << 8) | u64::from(*b))
    } else {
        field
            .iter()
            .rev()
            .fold(0, |sum, b| (sum << 8) | u64::from(*b))
    })
}

fn find(bytes: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    bytes
        .get(from..)?
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|at| at + from)
}

fn stata_width(code: u64, xml: bool) -> Option<usize> {
    match (xml, code) {
        (true, 1..=2045) | (false, 1..=244) => Some(code as usize),
        (true, 65526 | 32768) | (false, 255) => Some(8),
        (true, 65527 | 65528) | (false, 253 | 254) => Some(4),
        (true, 65529) | (false, 252) => Some(2),
        (true, 65530) | (false, 251) => Some(1),
        _ => None,
    }
}

const NAME: &str = "variable name text with no checksum";
const LABEL: &str = "variable label text with no checksum";
const CELLS: &str = "stored row cells with no checksum";
const PAYLOAD: &str = "stored long-string payload with no checksum";
const VALUE_LABELS: &str = "stored value-label codes and text with no checksum";

fn value_label_tables(
    bytes: &[u8],
    mut at: usize,
    end: usize,
    big_endian: bool,
    xml: bool,
    name_width: usize,
    found: &mut Vec<ValueRange>,
) {
    let total = bytes.len();
    while at + 4 <= end {
        let open = if xml { b"<lbl>".len() } else { 0 };
        if xml && bytes.get(at..at + open) != Some(b"<lbl>") {
            return;
        }
        let Some(size) = uint(bytes, at + open, 4, big_endian) else {
            return;
        };
        let body = at + open + 4 + name_width + 3;
        let (Some(n), Some(text_len)) = (
            uint(bytes, body, 4, big_endian),
            uint(bytes, body + 4, 4, big_endian),
        ) else {
            return;
        };
        let (n, text_len) = (n as usize, text_len as usize);
        let table = body + 8;
        let values = table + 4 * n;
        let text = values + 4 * n;
        push(found, values, 4 * n, total, VALUE_LABELS);
        push(found, text, text_len, total, VALUE_LABELS);
        let next = at + open + 4 + size as usize + if xml { b"</lbl>".len() } else { 0 };
        if next <= at {
            return;
        }
        at = next;
    }
}

fn stata_old(bytes: &[u8], found: &mut Vec<ValueRange>) -> Option<()> {
    let release = *bytes.first()?;
    let big_endian = match bytes.get(1)? {
        1 => true,
        2 => false,
        _ => return None,
    };
    let count = uint(bytes, 4, 2, big_endian)? as usize;
    let rows = uint(bytes, 6, 4, big_endian)? as usize;
    let format_width = if release == 113 { 12 } else { 49 };
    let total = bytes.len();
    let codes = 109;
    let names = codes + count;
    let sort = names + 33 * count;
    let formats = sort + 2 * (count + 1);
    let value_label_names = formats + format_width * count;
    let labels = value_label_names + 33 * count;
    let mut at = labels + 81 * count;
    push(found, names, 33 * count, total, NAME);
    push(found, value_label_names, 33 * count, total, NAME);
    push(found, labels, 81 * count, total, LABEL);
    let mut row_len = 0;
    for code in bytes.get(codes..names)? {
        row_len += stata_width(u64::from(*code), false)?;
    }
    loop {
        let kind = uint(bytes, at, 1, big_endian)?;
        let len = uint(bytes, at + 1, 4, big_endian)? as u32 as i32;
        at += 5;
        if kind == 0 && len == 0 {
            break;
        }
        at += usize::try_from(len).ok()?;
    }
    let data = rows.checked_mul(row_len)?;
    push(found, at, data, total, CELLS);
    value_label_tables(bytes, at + data, total, big_endian, false, 33, found);
    Some(())
}

fn stata_xml(bytes: &[u8], found: &mut Vec<ValueRange>) -> Option<()> {
    let release: u16 = std::str::from_utf8(bytes.get(28..31)?).ok()?.parse().ok()?;
    let big_endian =
        find(bytes, b"<byteorder>", 0).and_then(|at| bytes.get(at + 11..at + 14)) == Some(b"MSF");
    let k = find(bytes, b"<K>", 0)? + 3;
    let count = uint(bytes, k, if release == 119 { 4 } else { 2 }, big_endian)? as usize;
    let n = find(bytes, b"<N>", k)? + 3;
    let rows = uint(bytes, n, if release == 117 { 4 } else { 8 }, big_endian)? as usize;
    let map = find(bytes, b"<map>", n)? + 5;
    let section = |index: usize| uint(bytes, map + 8 * index, 8, big_endian).map(|at| at as usize);
    let utf8 = release >= 118;
    let (name_width, label_width) = if utf8 { (129, 321) } else { (33, 81) };
    let total = bytes.len();
    push(
        found,
        section(3)? + "<varnames>".len(),
        name_width * count,
        total,
        NAME,
    );
    push(
        found,
        section(6)? + "<value_label_names>".len(),
        name_width * count,
        total,
        NAME,
    );
    push(
        found,
        section(7)? + "<variable_labels>".len(),
        label_width * count,
        total,
        LABEL,
    );
    let mut row_len = 0;
    for index in 0..count {
        let code = uint(
            bytes,
            section(2)? + "<variable_types>".len() + 2 * index,
            2,
            big_endian,
        )?;
        row_len += stata_width(code, true)?;
    }
    push(
        found,
        section(9)? + "<data>".len(),
        rows.checked_mul(row_len)?,
        total,
        CELLS,
    );
    let (strls, strl_end) = (section(10)? + "<strls>".len(), section(11)?);
    let offset_width = if release == 117 { 4 } else { 8 };
    let mut at = strls;
    while bytes.get(at..at + 3) == Some(b"GSO") {
        let len_at = at + 7 + offset_width + 1;
        let len = uint(bytes, len_at, 4, big_endian)? as usize;
        push(found, len_at + 4, len, total, PAYLOAD);
        at = len_at + 4 + len;
        if at >= strl_end {
            break;
        }
    }
    value_label_tables(
        bytes,
        section(11)? + "<value_labels>".len(),
        section(12)?,
        big_endian,
        true,
        name_width,
        found,
    );
    Some(())
}

fn xpt(bytes: &[u8], found: &mut Vec<ValueRange>) -> Option<()> {
    let namestr = find(bytes, b"HEADER RECORD*******NAMESTR HEADER RECORD", 0)?;
    let count: usize = std::str::from_utf8(bytes.get(namestr + 54..namestr + 58)?)
        .ok()?
        .trim()
        .parse()
        .ok()?;
    let first = namestr + 80;
    for index in 0..count {
        let start = first + 140 * index;
        push(found, start + 8, 8, bytes.len(), NAME);
        push(found, start + 16, 40, bytes.len(), LABEL);
    }
    let obs = find(bytes, b"HEADER RECORD*******OBS", first)?;
    push(found, obs + 80, bytes.len(), bytes.len(), CELLS);
    Some(())
}

pub(super) fn value_ranges(format: &str, bytes: &[u8]) -> Vec<ValueRange> {
    let mut found = Vec::new();
    let _ = match format {
        "dta" if bytes.starts_with(b"<stata_dta>") => stata_xml(bytes, &mut found),
        "dta" => stata_old(bytes, &mut found),
        "xpt" => xpt(bytes, &mut found),
        "orc" => super::orc::orc(bytes, &mut found),
        "xls" => super::xls::xls(bytes, &mut found),
        "arrow" => super::arrow::arrow(bytes, &mut found),
        "parquet" => super::parquet::parquet(bytes, &mut found),
        _ => None,
    };
    found
}
