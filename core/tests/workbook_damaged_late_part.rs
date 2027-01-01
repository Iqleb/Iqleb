use crate::common::{convert_to, csv_text::csv_text};
use iqleb_core::OutputFormat;

#[test]
fn damage_after_the_first_batch_is_refused_in_our_words() {
    let dir = tempfile::tempdir().unwrap();
    let rows: String = (0..30_000).map(|k| format!("{k},s{k},{k}.5\n")).collect();
    let csv = dir.path().join("src.csv");
    std::fs::write(&csv, format!("i,s,f\n{rows}")).unwrap();
    let book = convert_to(&csv, OutputFormat::Xlsx);

    let (start, length) = {
        let mut archive = zip::ZipArchive::new(std::fs::File::open(&book).unwrap()).unwrap();
        let entry = archive.by_name("xl/worksheets/sheet1.xml").unwrap();
        (
            entry.data_start().unwrap() as usize,
            entry.compressed_size() as usize,
        )
    };
    let mut bytes = std::fs::read(&book).unwrap();
    bytes[start + length * 9 / 10] ^= 0xFF;
    std::fs::write(&book, bytes).unwrap();

    let error = csv_text(&book).unwrap_err();
    assert_eq!(error.kind(), "invalid-data", "{error}");
    assert!(
        error.to_string().ends_with("it is probably damaged"),
        "{error}"
    );
    assert!(!error.to_string().contains("deflate"), "{error}");
}
