use crate::{SHARED_STRING_ROWS, SHARED_STRING_TERMS, XLSX_ROWS};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use iqleb_core::OutputFormat;
use rust_xlsxwriter::Workbook;

use crate::csv::write_mixed_csv;
use crate::support::{convert_to, ensure, word, Rng, WORDS};

fn xlsx_from_csv(name: &str, write_csv: impl FnOnce(&Path)) -> PathBuf {
    ensure(name, |path| {
        let csv = path.with_file_name(name.replace(".xlsx", "-source.csv"));
        write_csv(&csv);
        convert_to(&csv, path, OutputFormat::Xlsx);
        fs::remove_file(&csv).expect("remove xlsx source csv");
    })
}

pub fn xlsx() -> PathBuf {
    xlsx_from_csv("sheet.xlsx", |csv| write_mixed_csv(csv, XLSX_ROWS, 6))
}

fn shared_string_csv(seed: u64, mut cell: impl FnMut(&mut Rng, usize) -> String) -> String {
    let mut out = "id,category,region,tag\n".to_string();
    let mut rng = Rng::new(seed);
    for i in 0..SHARED_STRING_ROWS {
        let [category, region, tag] = [(); 3].map(|()| cell(&mut rng, i));
        writeln!(out, "{i},{category},{region},{tag}").unwrap();
    }
    out
}

pub fn shared_repetitive_source_csv() -> String {
    shared_string_csv(12, |rng, _| word(rng).to_string())
}

pub fn shared_unique_source_csv() -> String {
    shared_string_csv(13, |rng, i| format!("{}-{i}", word(rng)))
}

pub fn shared_moderate_source_csv() -> String {
    shared_string_csv(16, |rng, _| {
        let term = rng.below(SHARED_STRING_TERMS as u64) as usize;
        format!("{}-{term:04}", WORDS[term % WORDS.len()])
    })
}

pub fn xlsx_shared_repetitive() -> PathBuf {
    xlsx_from_csv("shared-repetitive.xlsx", |csv| {
        fs::write(csv, shared_repetitive_source_csv()).expect("write xlsx source csv")
    })
}

pub fn xlsx_shared_unique() -> PathBuf {
    xlsx_from_csv("shared-unique.xlsx", |csv| {
        fs::write(csv, shared_unique_source_csv()).expect("write xlsx source csv")
    })
}

fn write_shared_table_xlsx(path: &Path, csv: &str) {
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    for (row, line) in csv.lines().enumerate() {
        for (column, cell) in line.split(',').enumerate() {
            let (row, column) = (row as u32, column as u16);
            match cell.parse::<f64>() {
                Ok(number) if row > 0 && column == 0 => sheet.write_number(row, column, number),
                _ => sheet.write_string(row, column, cell),
            }
            .expect("write a shared-string corpus cell");
        }
    }
    workbook
        .save(path)
        .expect("save a shared-string corpus workbook");
}

pub fn xlsx_shared_table_repetitive() -> PathBuf {
    ensure("shared-table-repetitive.xlsx", |path| {
        write_shared_table_xlsx(path, &shared_repetitive_source_csv())
    })
}

pub fn xlsx_shared_table_moderate() -> PathBuf {
    ensure("shared-table-moderate.xlsx", |path| {
        write_shared_table_xlsx(path, &shared_moderate_source_csv())
    })
}

pub fn xlsx_shared_table_unique() -> PathBuf {
    ensure("shared-table-unique.xlsx", |path| {
        write_shared_table_xlsx(path, &shared_unique_source_csv())
    })
}
