use crate::*;
use std::path::PathBuf;

#[test]
fn xlsb_and_ods_map_and_behave_like_workbooks() {
    for (ext, expected) in [("xlsb", InputFormat::Xlsb), ("ods", InputFormat::Ods)] {
        assert_eq!(InputFormat::from_extension(ext), Some(expected), ".{ext}");
        assert!(expected.is_workbook(), ".{ext} should be a workbook");
        let twinless = if expected == InputFormat::Ods {
            &OutputFormat::ALL[..12]
        } else {
            &OutputFormat::ALL[..13]
        };
        let outputs = allowed_outputs(expected);
        assert_eq!(
            &outputs[..outputs.len() - 2],
            twinless,
            ".{ext} offers every tabular format but its own"
        );
        assert_eq!(outputs[outputs.len() - 2], OutputFormat::Markdown, ".{ext}");
        assert_eq!(outputs.last(), Some(&OutputFormat::Pdf), ".{ext}");
    }
    assert_eq!(
        InputFormat::from_path(&PathBuf::from("Book.XLSB")),
        Ok(InputFormat::Xlsb)
    );
    assert_eq!(
        InputFormat::from_path(&PathBuf::from("sheet.ods")),
        Ok(InputFormat::Ods)
    );
    assert_eq!(InputFormat::Xlsb.label(), "Excel (xlsb)");
    assert_eq!(InputFormat::Ods.label(), "OpenDocument Spreadsheet");
}

#[test]
fn arrow_and_feather_map_to_the_same_format_with_no_output_twin() {
    for ext in ["arrow", "feather"] {
        assert_eq!(InputFormat::from_extension(ext), Some(InputFormat::Arrow));
    }
    assert!(!InputFormat::Arrow.is_workbook());
    let outputs = allowed_outputs(InputFormat::Arrow);
    assert!(
        !outputs.contains(&OutputFormat::Arrow),
        "no self-conversion"
    );
    assert_eq!(outputs.len(), 13);
    assert_eq!(
        InputFormat::from_path(&PathBuf::from("data.ARROW")),
        Ok(InputFormat::Arrow)
    );
    assert_eq!(
        InputFormat::from_path(&PathBuf::from("data.Feather")),
        Ok(InputFormat::Arrow)
    );
    assert_eq!(InputFormat::Arrow.label(), "Arrow IPC (Feather)");
    assert_eq!(OutputFormat::Arrow.extension(), "arrow");
    assert_eq!(
        OutputFormat::from_extension("arrow"),
        Some(OutputFormat::Arrow)
    );
    assert_eq!(
        OutputFormat::from_extension("feather"),
        Some(OutputFormat::Arrow)
    );
    assert_eq!(
        OutputFormat::from_token("feather"),
        Some(OutputFormat::Arrow)
    );
}

#[test]
fn avro_maps_to_a_read_only_single_table_format() {
    assert_eq!(InputFormat::from_extension("avro"), Some(InputFormat::Avro));
    assert_eq!(
        InputFormat::from_path(&PathBuf::from("events.AVRO")),
        Ok(InputFormat::Avro)
    );
    assert_eq!(InputFormat::Avro.family(), Family::Tabular);
    assert!(!InputFormat::Avro.is_workbook());
    assert!(!InputFormat::Avro.has_sheets());
    assert_eq!(InputFormat::Avro.label(), "Avro");
    assert_eq!(OutputFormat::from_extension("avro"), None);
    assert_eq!(
        allowed_outputs(InputFormat::Avro),
        [&OutputFormat::ALL[..13], &[OutputFormat::Markdown]].concat(),
        "read-only Avro has no output twin to exclude"
    );
}

#[test]
fn orc_maps_to_a_read_only_single_table_format() {
    assert_eq!(InputFormat::from_extension("orc"), Some(InputFormat::Orc));
    assert_eq!(
        InputFormat::from_path(&PathBuf::from("events.ORC")),
        Ok(InputFormat::Orc)
    );
    assert_eq!(InputFormat::Orc.family(), Family::Tabular);
    assert!(!InputFormat::Orc.is_workbook());
    assert!(!InputFormat::Orc.has_sheets());
    assert_eq!(InputFormat::Orc.label(), "ORC");
    assert_eq!(OutputFormat::from_extension("orc"), None);
    assert_eq!(
        allowed_outputs(InputFormat::Orc),
        [&OutputFormat::ALL[..13], &[OutputFormat::Markdown]].concat(),
        "read-only ORC has no output twin to exclude"
    );
}

#[test]
fn docx_maps_to_a_document_input_with_markdown_and_plain_text_targets() {
    assert_eq!(InputFormat::from_extension("docx"), Some(InputFormat::Docx));
    assert_eq!(InputFormat::from_extension("DOCX"), Some(InputFormat::Docx));
    assert_eq!(
        InputFormat::from_path(&PathBuf::from("letter.DOCX")),
        Ok(InputFormat::Docx)
    );
    assert_eq!(InputFormat::Docx.family(), Family::Document);
    assert!(!InputFormat::Docx.is_workbook());
    assert!(!InputFormat::Docx.has_sheets());
    assert_eq!(InputFormat::Docx.label(), "DOCX document");
    assert!(INPUT_EXTENSIONS.contains(&"docx"));
    assert_eq!(
        allowed_outputs(InputFormat::Docx),
        &[
            OutputFormat::Markdown,
            OutputFormat::PlainText,
            OutputFormat::Html,
            OutputFormat::Epub,
            OutputFormat::Odt
        ],
        "DOCX offers the bounded markdown, plain-text and HTML targets"
    );
    assert_eq!(
        OutputFormat::from_extension("docx"),
        Some(OutputFormat::Docx)
    );
}

#[test]
fn pdf_maps_to_the_docx_markdown_plain_text_html_and_beta_xlsx_targets() {
    assert_eq!(InputFormat::from_extension("pdf"), Some(InputFormat::Pdf));
    assert_eq!(
        InputFormat::from_path(&PathBuf::from("report.PDF")),
        Ok(InputFormat::Pdf)
    );
    assert_eq!(InputFormat::Pdf.family(), Family::Document);
    assert!(!InputFormat::Pdf.is_workbook());
    assert!(!InputFormat::Pdf.has_sheets());
    assert_eq!(InputFormat::Pdf.label(), "PDF document");
    assert!(INPUT_EXTENSIONS.contains(&"pdf"));
    assert_eq!(
        allowed_outputs(InputFormat::Pdf),
        &[
            OutputFormat::Parquet,
            OutputFormat::Arrow,
            OutputFormat::Csv,
            OutputFormat::Tsv,
            OutputFormat::Psv,
            OutputFormat::Json,
            OutputFormat::Jsonl,
            OutputFormat::Xlsx,
            OutputFormat::Ods,
            OutputFormat::Docx,
            OutputFormat::Markdown,
            OutputFormat::PlainText,
            OutputFormat::Html,
            OutputFormat::Epub,
            OutputFormat::Pptx
        ]
    );
    assert_eq!(OutputFormat::Docx.family(), Family::Document);
    assert_eq!(OutputFormat::Docx.extension(), "docx");
}

#[test]
fn markdown_aliases_use_an_explicit_plain_text_target_and_txt_stays_tabular() {
    for ext in ["md", "markdown", "MD", "MARKDOWN"] {
        assert_eq!(
            InputFormat::from_extension(ext),
            Some(InputFormat::Markdown)
        );
    }
    assert_eq!(
        InputFormat::from_path(&PathBuf::from("notes.release.MARKDOWN")),
        Ok(InputFormat::Markdown)
    );
    assert_eq!(InputFormat::Markdown.family(), Family::Document);
    assert_eq!(InputFormat::Markdown.label(), "Markdown document");
    assert_eq!(
        allowed_outputs(InputFormat::Markdown),
        &[
            OutputFormat::Docx,
            OutputFormat::PlainText,
            OutputFormat::Html,
            OutputFormat::Epub,
            OutputFormat::Odt
        ]
    );
    assert!(INPUT_EXTENSIONS.contains(&"md"));
    assert!(INPUT_EXTENSIONS.contains(&"markdown"));

    assert_eq!(InputFormat::Txt.family(), Family::Tabular);
    assert!(!allowed_outputs(InputFormat::Txt).contains(&OutputFormat::Docx));
    assert!(!allowed_outputs(InputFormat::Txt).contains(&OutputFormat::PlainText));
    assert_eq!(
        OutputFormat::from_extension("md"),
        Some(OutputFormat::Markdown)
    );
    assert_eq!(
        OutputFormat::from_extension("markdown"),
        Some(OutputFormat::Markdown)
    );
    assert_eq!(OutputFormat::from_extension("pdf"), Some(OutputFormat::Pdf));
    assert!(OutputFormat::from_extension("txt").is_none());
    assert_eq!(OutputFormat::PlainText.extension(), "txt");
    assert_eq!(OutputFormat::PlainText.token(), "plain-text");
    assert_eq!(
        OutputFormat::from_token("plain-text"),
        Some(OutputFormat::PlainText)
    );
    assert_eq!(
        OutputFormat::from_token("markdown"),
        Some(OutputFormat::Markdown)
    );
    assert!(OutputFormat::from_token("txt").is_none());
}

#[test]
fn sqlite_spellings_map_to_one_format_that_has_tables_but_is_no_workbook() {
    for ext in ["db", "sqlite", "sqlite3"] {
        assert_eq!(InputFormat::from_extension(ext), Some(InputFormat::Sqlite));
        assert_eq!(
            allowed_outputs(InputFormat::Sqlite),
            [&OutputFormat::ALL[..13], &[OutputFormat::Markdown]].concat(),
            ".{ext} is read-only, so it has no output twin to exclude"
        );
    }
    assert_eq!(InputFormat::Sqlite.family(), Family::Tabular);
    assert!(!InputFormat::Sqlite.is_workbook());
    assert!(InputFormat::Sqlite.has_sheets());
    assert_eq!(OutputFormat::from_extension("sqlite"), None);
    assert_eq!(
        InputFormat::from_path(&PathBuf::from("app.DB")),
        Ok(InputFormat::Sqlite)
    );
    assert_eq!(
        InputFormat::from_path(&PathBuf::from("Chinook.Sqlite3")),
        Ok(InputFormat::Sqlite)
    );
    assert_eq!(InputFormat::Sqlite.label(), "SQLite");
}

#[test]
fn stata_is_a_read_only_tabular_input_without_sheets() {
    assert_eq!(InputFormat::from_extension("DTA"), Some(InputFormat::Stata));
    assert_eq!(
        allowed_outputs(InputFormat::Stata),
        allowed_outputs(InputFormat::Sqlite)
    );
    assert_eq!(InputFormat::Stata.family(), Family::Tabular);
    assert!(InputFormat::Stata.is_input_only());
    assert!(!InputFormat::Stata.has_sheets());
    assert!(!InputFormat::Stata.reads_compressed());
    assert_eq!(OutputFormat::from_extension("dta"), None);
    assert_eq!(
        InputFormat::from_path(&PathBuf::from("survey.DTA")),
        Ok(InputFormat::Stata)
    );
    assert_eq!(InputFormat::Stata.label(), "Stata");
}

#[test]
fn xpt_is_a_read_only_tabular_input_with_members_as_tables() {
    assert_eq!(InputFormat::from_extension("XPT"), Some(InputFormat::Xpt));
    assert_eq!(
        allowed_outputs(InputFormat::Xpt),
        allowed_outputs(InputFormat::Stata)
    );
    assert_eq!(InputFormat::Xpt.family(), Family::Tabular);
    assert!(InputFormat::Xpt.is_input_only());
    assert!(InputFormat::Xpt.has_sheets());
    assert!(!InputFormat::Xpt.is_workbook());
    assert!(!InputFormat::Xpt.reads_compressed());
    assert_eq!(OutputFormat::from_extension("xpt"), None);
    assert_eq!(
        InputFormat::from_path(&PathBuf::from("trial.XPT")),
        Ok(InputFormat::Xpt)
    );
    assert_eq!(InputFormat::Xpt.label(), "SAS transport");
}

#[test]
fn xml_is_a_read_only_tabular_input_with_record_elements_as_tables() {
    assert_eq!(InputFormat::from_extension("XML"), Some(InputFormat::Xml));
    assert_eq!(
        allowed_outputs(InputFormat::Xml),
        allowed_outputs(InputFormat::Stata)
    );
    assert_eq!(InputFormat::Xml.family(), Family::Tabular);
    assert!(InputFormat::Xml.is_input_only());
    assert!(InputFormat::Xml.has_sheets());
    assert!(!InputFormat::Xml.is_workbook());
    assert!(!InputFormat::Xml.reads_compressed());
    assert_eq!(OutputFormat::from_extension("xml"), None);
    assert_eq!(
        InputFormat::from_path(&PathBuf::from("feed.XML")),
        Ok(InputFormat::Xml)
    );
    assert!(InputFormat::from_path(&PathBuf::from("feed.xml.gz")).is_err());
    assert_eq!(InputFormat::Xml.label(), "XML records");
}

#[test]
fn every_workbook_has_sheets() {
    for ext in INPUT_EXTENSIONS {
        let input = InputFormat::from_extension(ext).unwrap();
        assert!(
            !input.is_workbook() || input.has_sheets(),
            ".{ext} is a workbook but doesn't report sheets"
        );
    }
    assert!(INPUT_EXTENSIONS.iter().any(|ext| {
        let input = InputFormat::from_extension(ext).unwrap();
        input.has_sheets() && !input.is_workbook()
    }));
}

#[test]
fn html_tables_is_a_read_only_tabular_input_chosen_by_token_not_extension() {
    assert_eq!(
        InputFormat::from_token("html-tables"),
        Some(InputFormat::HtmlTables)
    );
    assert_eq!(
        InputFormat::from_token("HTML-Tables"),
        Some(InputFormat::HtmlTables)
    );
    assert_eq!(InputFormat::from_token("csv"), Some(InputFormat::Csv));
    assert_eq!(InputFormat::from_token("html"), Some(InputFormat::Html));
    assert_eq!(InputFormat::from_token("nonsense"), None);
    assert_eq!(InputFormat::from_extension("html"), Some(InputFormat::Html));
    assert_eq!(InputFormat::from_extension("htm"), Some(InputFormat::Html));
    assert!(!INPUT_EXTENSIONS.contains(&"html-tables"));
    assert_eq!(
        allowed_outputs(InputFormat::HtmlTables),
        allowed_outputs(InputFormat::Stata)
    );
    assert_eq!(InputFormat::HtmlTables.family(), Family::Tabular);
    assert!(InputFormat::HtmlTables.is_input_only());
    assert!(InputFormat::HtmlTables.has_sheets());
    assert!(!InputFormat::HtmlTables.reads_compressed());
    assert_eq!(InputFormat::HtmlTables.label(), "HTML tables");
}

#[test]
fn no_extension_selects_a_chosen_format() {
    for format in CHOSEN_INPUT_FORMATS {
        assert!(!allowed_outputs(*format).is_empty(), "{format:?}");
        assert!(INPUT_EXTENSIONS
            .iter()
            .all(|ext| InputFormat::from_extension(ext) != Some(*format)));
    }
}
