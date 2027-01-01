#[path = "common/peak_alloc.rs"]
mod peak_alloc;

use peak_alloc::{peak_of, TrackingAllocator};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[global_allocator]
static ALLOCATOR: TrackingAllocator = TrackingAllocator;

static SERIAL: Mutex<()> = Mutex::new(());

const MIB: usize = 1024 * 1024;
const BUDGET_MIB: usize = 128;
const FORMULA_BYTES: usize = 20_000;
const LARGEST_CONVERTING: u32 = 1_670;
const FIRST_REFUSED: u32 = 1_700;

struct Seeded(u64);

impl Seeded {
    fn bytes(&mut self, count: usize) -> Vec<u8> {
        (0..count)
            .map(|_| {
                self.0 ^= self.0 << 13;
                self.0 ^= self.0 >> 7;
                self.0 ^= self.0 << 17;
                (self.0 >> 24) as u8
            })
            .collect()
    }
}

fn record(typ: u16, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    if typ < 0x80 {
        out.push(typ as u8);
    } else {
        out.push((typ & 0x7F) as u8 | 0x80);
        out.push((typ >> 7) as u8);
    }
    let mut length = body.len();
    loop {
        let byte = (length & 0x7F) as u8;
        length >>= 7;
        if length == 0 {
            out.push(byte);
            break;
        }
        out.push(byte | 0x80);
    }
    out.extend_from_slice(body);
    out
}

fn wide(text: &str) -> Vec<u8> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut out = (units.len() as u32).to_le_bytes().to_vec();
    out.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
    out
}

fn cell(typ: u16, value: &[u8]) -> Vec<u8> {
    record(typ, &[vec![0; 8], value.to_vec()].concat())
}

fn formula_book(dir: &Path, formulas: u32) -> PathBuf {
    let mut seed = Seeded(7);
    let mut sheet = record(0x81, &[]);
    let dimension: Vec<u8> = [0, formulas, 0, 0]
        .iter()
        .flat_map(|value: &u32| value.to_le_bytes())
        .collect();
    sheet.extend(record(0x94, &dimension));
    sheet.extend(record(0x91, &[]));
    sheet.extend(record(0x00, &0u32.to_le_bytes()));
    sheet.extend(cell(0x06, &wide("h")));
    for index in 1..=formulas {
        sheet.extend(record(0x00, &index.to_le_bytes()));
        let mut value = vec![0u8; 8];
        value.extend([0, 0]);
        value.extend((FORMULA_BYTES as u32).to_le_bytes());
        value.extend(seed.bytes(FORMULA_BYTES));
        sheet.extend(cell(0x09, &value));
    }
    sheet.extend(record(0x92, &[]));

    let mut bundle = 0u32.to_le_bytes().to_vec();
    bundle.extend(1u32.to_le_bytes());
    bundle.extend(wide("rId1"));
    bundle.extend(wide("Sheet1"));
    let mut workbook = record(0x99, &[0, 0, 0, 0]);
    workbook.extend(record(0x9C, &bundle));
    workbook.extend(record(0x90, &[]));
    workbook.extend(record(0x9D, &[0; 4]));
    let relationships = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.bin"/></Relationships>"#;

    let path = dir.join(format!("formulas{formulas}.xlsb"));
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    for (name, body) in [
        ("xl/_rels/workbook.bin.rels", relationships.to_vec()),
        ("xl/workbook.bin", workbook),
        ("xl/worksheets/sheet1.bin", sheet),
    ] {
        zip.start_file(name, options).unwrap();
        zip.write_all(&body).unwrap();
    }
    zip.finish().unwrap();
    path
}

fn convert_with_budget(input: &Path, budget_mib: usize) -> Result<(), iqleb_core::IqlebError> {
    std::env::set_var("IQLEB_MEMORY_BUDGET_MB", budget_mib.to_string());
    let options = iqleb_core::ConvertOptions {
        to: iqleb_core::OutputFormat::Csv,
        ..Default::default()
    };
    iqleb_core::convert(input, &input.with_extension("csv"), &options, |_| {}).map(drop)
}

#[test]
fn the_largest_converting_formula_workbook_peaks_below_the_budget() {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let book = formula_book(dir.path(), LARGEST_CONVERTING);
    let (_, peak) = peak_of(|| convert_with_budget(&book, BUDGET_MIB).unwrap());
    assert!(peak < BUDGET_MIB * MIB, "peak {} MiB", peak / MIB);
}

#[test]
fn a_formula_workbook_past_the_largest_converting_one_is_refused() {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let book = formula_book(dir.path(), FIRST_REFUSED);
    let error = convert_with_budget(&book, BUDGET_MIB).unwrap_err();
    assert_eq!(error.kind(), "needs-memory");
}
