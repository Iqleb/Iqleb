use iqleb_core::OutputFormat;

use crate::common::xls_book::write_xls;
use crate::common::xlsb_book::write_xlsb_numbers;
use crate::common::{convert_to, write_file};

use super::support::{export_cells, extract, extracted_words, to_pdf, words};

const TABLE: &str = "name,amount,city\nAlice,1.50,Paris\nمحمد,1e3,القاهرة\nשלום,TRUE,\n";

#[test]
fn every_listed_source_prints_the_text_its_csv_export_carries() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "t.csv", TABLE);
    let sources = [
        csv.clone(),
        write_file(dir.path(), "t.tsv", TABLE.replace(',', "\t")),
        convert_to(&csv, OutputFormat::Xlsx),
        convert_to(&csv, OutputFormat::Ods),
        write_xls(dir.path(), "t.xls", "word", 600, 1),
        write_xlsb_numbers(dir.path(), "t.xlsb", 3, 3),
    ];
    for source in sources {
        let (pdf, report) = to_pdf(&source, dir.path());
        let pages = extract(&pdf).pages;
        let cells = export_cells(&source, dir.path());
        let header: Vec<String> = words(&cells[..1], 1);
        let body = |words: Vec<String>| -> Vec<String> {
            words
                .into_iter()
                .filter(|word| !header.contains(word))
                .collect()
        };
        assert_eq!(
            body(extracted_words(&pages)),
            body(words(&cells, 1)),
            "{source:?}"
        );
        assert_eq!(report.rows as usize, cells.len() - 1, "{source:?}");
    }
}

#[test]
fn delimited_values_print_as_the_csv_export_normalises_them() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "n.csv", "n\n1.50\n1e3\n");
    let (pdf, _) = to_pdf(&csv, dir.path());
    let text = extract(&pdf).pages.concat();
    assert!(text.contains(&"1.5".to_string()));
    assert!(text.contains(&"1000.0".to_string()));
    assert!(!text.contains(&"1e3".to_string()));
}
