use iqleb_formats::{InputFormat, OutputFormat};
use iqleb_shell_ext::menu::{every_input_allows, offers};

#[test]
fn a_txt_offers_the_document_targets_beside_the_tabular_ones() {
    for to in [
        OutputFormat::Markdown,
        OutputFormat::Docx,
        OutputFormat::Parquet,
        OutputFormat::Xlsx,
    ] {
        assert!(offers(InputFormat::Txt, to), "{to:?}");
    }
    for to in [OutputFormat::Html, OutputFormat::Epub, OutputFormat::Odt] {
        assert!(!offers(InputFormat::Txt, to), "{to:?}");
    }
    assert!(!offers(InputFormat::Csv, OutputFormat::Docx));
}

#[test]
fn a_txt_with_a_table_keeps_only_the_shared_targets() {
    let selection = [InputFormat::Txt, InputFormat::Csv];
    assert!(every_input_allows(&selection, OutputFormat::Parquet));
    assert!(!every_input_allows(&selection, OutputFormat::Docx));
}
