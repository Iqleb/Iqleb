use crate::common::cut_file::assert_cut_is_seen;
use crate::common::{parallel, write_file};
use crate::excel_legacy_allocation::{
    container, dimensions, number, valid_workbook, workbook_stream,
};
use iqleb_core::{convert, inspect, ConvertOptions, IqlebError, OutputFormat};
use std::path::Path;

const LIBRARY_TEXT: [&str; 4] = ["Xls error", "Cfb error", "Invalid OLE", "needs-memory"];

fn refusals(dir: &Path, bytes: &[u8]) -> Vec<IqlebError> {
    let path = write_file(dir, "damaged.xls", bytes);
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let converted = convert(&path, &dir.join("out.csv"), &options, |_| {});
    let inspected = inspect(&path, None);
    converted.err().into_iter().chain(inspected.err()).collect()
}

fn assert_damaged_wording(error: &IqlebError, what: &str) {
    let text = error.to_string();
    assert_ne!(error.kind(), "foreign", "{what}: {text}");
    assert_ne!(error.kind(), "needs-memory", "{what}: {text}");
    for library in LIBRARY_TEXT {
        assert!(!text.contains(library), "{what}: {text}");
    }
}

#[test]
fn a_dimensions_record_no_valid_file_has_is_refused_as_damaged() {
    let dir = tempfile::tempdir().unwrap();
    for (rows, columns) in [(0xFFFF_FFF0u32, 256u16), (1 << 20, 256), (65_537, 256)] {
        let stream = workbook_stream(&[dimensions(rows, columns), number(0, 0)]);
        let bytes = container(&stream).bytes();
        let found = refusals(dir.path(), &bytes);
        assert_eq!(found.len(), 2, "{rows} rows");
        for error in &found {
            assert_damaged_wording(error, &format!("{rows} rows"));
            assert!(error.to_string().contains("damaged"), "{error}");
        }
    }
}

#[test]
fn seeded_byte_flips_and_cuts_of_a_small_xls_never_get_library_text() {
    let valid = valid_workbook().bytes();
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut damaged = Vec::new();
    for at in 0..valid.len() {
        for value in [0xFF, (next() & 0xFF) as u8] {
            damaged.push((format!("byte {at} set to {value}"), Damage::Byte(at, value)));
        }
    }
    for length in (0..valid.len()).step_by(7) {
        damaged.push((format!("cut at {length}"), Damage::Cut(length)));
    }
    let test =
        "xls_damaged_dimensions::seeded_byte_flips_and_cuts_of_a_small_xls_never_get_library_text";
    let swept = parallel::in_processes(test, 0..damaged.len(), |picked| {
        let dir = tempfile::tempdir().unwrap();
        let mut swept = 0;
        for (what, damage) in picked.map(|index| &damaged[index]) {
            let mut bytes = valid.clone();
            match *damage {
                Damage::Byte(at, value) => bytes[at] = value,
                Damage::Cut(length) => bytes.truncate(length),
            }
            let errors = refusals(dir.path(), &bytes);
            if let Damage::Cut(length) = *damage {
                assert_cut_is_seen("xls", &valid, length, !errors.is_empty());
            }
            for error in errors {
                assert_damaged_wording(&error, what);
            }
            swept += 1;
        }
        swept
    });
    assert!(swept.is_none_or(|swept| swept == damaged.len()));
}

enum Damage {
    Byte(usize, u8),
    Cut(usize),
}
