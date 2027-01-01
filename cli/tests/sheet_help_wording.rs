use iqleb_core::{pdf_selects_tables, OutputFormat};

use crate::common::{run_args, stdout_of};

#[test]
fn the_sheet_help_names_pdf_tables_and_the_inputs_with_nothing_to_select() {
    let help = stdout_of(&run_args(&["convert", "--help"]));
    let words = help.split_whitespace().collect::<Vec<_>>().join(" ");
    let (_, pdf) = words
        .split_once("A PDF's tables are selected for ")
        .unwrap();
    let (outputs, rest) = pdf.split_once(" output: --table p1-t1 ").unwrap();
    let named: Vec<&str> = outputs
        .split([',', ' '])
        .filter(|word| !word.is_empty() && *word != "and")
        .collect();
    assert_eq!(
        named,
        ["CSV", "TSV", "PSV", "JSON", "JSONL", "Parquet", "Arrow", "ODS"]
    );
    for name in named {
        let output = OutputFormat::from_token(&name.to_lowercase()).unwrap();
        assert!(pdf_selects_tables(output), "{name}");
    }
    assert!(!pdf_selects_tables(OutputFormat::Docx));
    assert!(
        rest.contains("Any other input (CSV, JSON, Parquet, DOCX, Markdown, ...), and a PDF converted to any other format, has nothing to select"),
        "{rest}"
    );
}
