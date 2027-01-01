use std::path::{Path, PathBuf};

use arrow::array::AsArray;

use super::text::decode_text;
use super::{open_with, VALUE_LABELS_KEY};
use crate::read::guard::{Budget, MAX_RESOLVED_TEXT_RATIO, TEST_FLOOR};
use crate::IqlebError;

const ROWS: u32 = 250;
const LABELS: u32 = 100;
const ROOMY: u64 = 1 << 32;

struct Family(u64);

impl Family {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn text(&mut self) -> Vec<u8> {
        let length = 16 * 1024 + (self.next() % 1024) as usize;
        (0..length)
            .map(|_| b'a' + (self.next() % 26) as u8)
            .collect()
    }
}

fn padded(text: &[u8], width: usize) -> Vec<u8> {
    let mut bytes = text.to_vec();
    bytes.resize(width, 0);
    bytes
}

fn stata_family(dir: &Path, seed: u64, rows: u32) -> (PathBuf, u64) {
    let text = Family(seed).text();
    let mut cells = Vec::new();
    for _ in 0..rows {
        cells.extend_from_slice(&1u32.to_le_bytes());
        cells.extend_from_slice(&1u32.to_le_bytes());
    }
    let mut strls = b"GSO".to_vec();
    strls.extend_from_slice(&1u32.to_le_bytes());
    strls.extend_from_slice(&1u32.to_le_bytes());
    strls.push(0x82);
    strls.extend_from_slice(&(text.len() as u32).to_le_bytes());
    strls.extend_from_slice(&text);
    stata_file(dir, 32768, 1, rows, [cells, strls, Vec::new()])
}

fn label_family(dir: &Path, seed: u64, labels: u32, columns: usize) -> (PathBuf, u64) {
    let mut family = Family(seed);
    let text = family.text();
    let mut table = labels.to_le_bytes().to_vec();
    table.extend((text.len() as u32).to_le_bytes());
    for _ in 0..labels {
        table.extend(((family.next() % text.len() as u64) as u32).to_le_bytes());
    }
    table.extend((0..labels).flat_map(u32::to_le_bytes));
    table.extend(text);
    let mut section = b"<lbl>".to_vec();
    section.extend((table.len() as u32).to_le_bytes());
    section.extend(padded(b"note", 33 + 3));
    section.extend(table);
    section.extend(b"</lbl>");
    stata_file(dir, 65530, columns, 0, [Vec::new(), Vec::new(), section])
}

fn stata_file(
    dir: &Path,
    kind: u16,
    columns: usize,
    rows: u32,
    [cells, strls, labels]: [Vec<u8>; 3],
) -> (PathBuf, u64) {
    let names = (0..columns)
        .flat_map(|column| padded(format!("note{column}").as_bytes(), 33))
        .collect();
    let mut out =
        b"<stata_dta><header><release>117</release><byteorder>LSF</byteorder><K>".to_vec();
    out.extend_from_slice(&(columns as u16).to_le_bytes());
    out.extend_from_slice(b"</K><N>");
    out.extend_from_slice(&rows.to_le_bytes());
    out.extend_from_slice(b"</N><label>\0</label><timestamp>\0</timestamp></header>");
    let map_at = out.len();
    let mut map = [0u64; 14];
    map[1] = map_at as u64;
    out.extend_from_slice(b"<map>");
    out.extend_from_slice(&[0u8; 14 * 8]);
    out.extend_from_slice(b"</map>");
    let sections: [(&str, Vec<u8>); 11] = [
        ("variable_types", kind.to_le_bytes().repeat(columns)),
        ("varnames", names),
        ("sortlist", vec![0; (columns + 1) * 2]),
        ("formats", padded(b"%9s", 49).repeat(columns)),
        ("value_label_names", padded(b"note", 33).repeat(columns)),
        ("variable_labels", vec![0; columns * 81]),
        ("characteristics", Vec::new()),
        ("data", cells),
        ("strls", strls),
        ("value_labels", labels),
        ("", Vec::new()),
    ];
    for (index, (name, body)) in sections.into_iter().enumerate() {
        map[index + 2] = out.len() as u64;
        if name.is_empty() {
            out.extend_from_slice(b"</stata_dta>");
        } else {
            out.extend_from_slice(format!("<{name}>").as_bytes());
            out.extend_from_slice(&body);
            out.extend_from_slice(format!("</{name}>").as_bytes());
        }
    }
    map[13] = out.len() as u64;
    for (index, entry) in map.iter().enumerate() {
        let at = map_at + "<map>".len() + index * 8;
        out[at..at + 8].copy_from_slice(&entry.to_le_bytes());
    }
    let path = dir.join("family.dta");
    std::fs::write(&path, &out).unwrap();
    (path, out.len() as u64)
}

fn decoded(path: &Path, limit: u64) -> Result<u64, IqlebError> {
    let source = open_with(path, false, Budget::new(path, limit))?;
    let mut total = 0u64;
    for batch in source.batches {
        total += batch?.column(0).as_string::<i32>().values().len() as u64;
    }
    Ok(total)
}

#[test]
fn seeded_stata_family_decodes_within_a_fixed_multiple_of_its_input() {
    TEST_FLOOR.with(|floor| floor.set(Some(1 << 20)));
    for (seed, rows) in [(7, ROWS), (11, ROWS * 8)] {
        let dir = tempfile::tempdir().unwrap();
        let (path, input_len) = stata_family(dir.path(), seed, rows);
        match decoded(&path, ROOMY) {
            Ok(total) => assert!(
                rows == ROWS && total <= input_len * MAX_RESOLVED_TEXT_RATIO,
                "{rows} rows decoded {total} bytes from {input_len}"
            ),
            Err(IqlebError::DecompressionBomb { .. }) => assert!(rows > ROWS, "{rows} rows"),
            Err(other) => panic!("{other}"),
        }
    }
}

#[test]
fn seeded_stata_family_is_held_to_the_memory_budget() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = stata_family(dir.path(), 13, ROWS * 8);
    let limit = 72 * 1024 * 1024;
    match decoded(&path, limit) {
        Err(error @ IqlebError::NeedsMemory { .. }) => {
            assert!(error.to_string().contains("Stata long strings"), "{error}")
        }
        other => panic!("{:?}", other.map_err(|error| error.to_string())),
    }
    let (path, _) = stata_family(dir.path(), 13, ROWS);
    assert!(decoded(&path, limit).is_ok());
}

fn label_charge(labels: u32, columns: usize) -> (u64, u64) {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = label_family(dir.path(), 17, labels, columns);
    let budget = Budget::new(&path, ROOMY);
    let source = open_with(&path, false, budget.clone()).unwrap();
    let held = source
        .schema
        .fields()
        .iter()
        .map(|field| field.metadata()[VALUE_LABELS_KEY].len() as u64)
        .sum();
    (budget.used(), held)
}

#[test]
fn seeded_stata_family_charges_the_labels_it_holds() {
    for labels in [LABELS, LABELS * 8] {
        for columns in [1, 8] {
            let (used, held) = label_charge(labels, columns);
            let (without, _) = label_charge(0, columns);
            assert!(used - without >= held + held / columns as u64);
        }
    }
}

#[test]
fn decoded_text_holds_no_more_memory_than_its_labels_are_charged() {
    let excess: Vec<_> = [(b'a', 1), (0xe9, 2), (0x80, 3)]
        .into_iter()
        .flat_map(|(byte, width)| [11, 700, 90_000].map(|length| (byte, width, length)))
        .filter_map(|(byte, width, length)| {
            let text = decode_text(&vec![byte; length], false).unwrap();
            assert_eq!(text.len(), length * width);
            (text.capacity() > length * 3).then(|| (byte, length, text.capacity()))
        })
        .collect();
    assert!(excess.is_empty(), "{excess:?}");
}

#[test]
fn seeded_stata_family_labels_are_held_to_the_memory_budget() {
    let dir = tempfile::tempdir().unwrap();
    let limit = 72 * 1024 * 1024;
    let (path, _) = label_family(dir.path(), 19, LABELS, 1);
    assert!(open_with(&path, false, Budget::new(&path, limit)).is_ok());
    let (path, _) = label_family(dir.path(), 19, LABELS * 8, 16);
    match open_with(&path, false, Budget::new(&path, limit)) {
        Err(error @ IqlebError::NeedsMemory { .. }) => {
            assert!(error.to_string().contains("Stata value labels"), "{error}")
        }
        other => panic!("{:?}", other.map(|_| ()).map_err(|error| error.to_string())),
    }
}
