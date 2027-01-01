use crate::common;
use crate::common::csv_text::csv_text;

use common::write_file;
use iqleb_core::{inspect, sheet_names};
use std::path::{Path, PathBuf};

const WORKBOOK_EXTENSIONS: [&str; 4] = ["xlsx", "xls", "xlsb", "ods"];
const SPELLINGS: [fn(&str) -> String; 3] = [str::to_lowercase, str::to_uppercase, |extension| {
    let mut letters = extension.chars();
    let first = letters.next().unwrap().to_uppercase().collect::<String>();
    first + letters.as_str()
}];
const HTML_PAGE: &str = "<html><head><meta charset=\"utf-8\"></head><body><table><tr><th>a</th><th>b</th></tr><tr><td>1</td><td>2</td></tr></table></body></html>\n";

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn workbooks() -> [(&'static str, PathBuf); 4] {
    [
        ("xlsx", fixture("chart-sheets/charted.xlsx")),
        ("xls", fixture("chart-sheets/charted.xls")),
        ("xlsb", fixture("chart-sheets/charted.xlsb")),
        ("ods", fixture("people.ods")),
    ]
}

fn assert_refused_as_not_a_workbook(path: &Path) {
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    let errors = [
        csv_text(path).unwrap_err(),
        inspect(path, None).unwrap_err(),
        sheet_names(path).unwrap_err(),
    ];
    for error in errors {
        assert_eq!(error.kind(), "invalid-data", "{name}: {error}");
        let message = error.to_string();
        assert!(message.contains("workbook"), "{name}: {message}");
        for internal in ["Cfb error", "_rels", "mimetype", "Invalid OLE"] {
            assert!(!message.contains(internal), "{name}: {message}");
        }
    }
}

#[test]
fn a_workbook_converts_from_its_content_under_every_workbook_extension_and_letter_case() {
    let dir = tempfile::tempdir().unwrap();
    for (own, source) in workbooks() {
        let expected = csv_text(&common::write_file(
            dir.path(),
            &format!("native-{own}.{own}"),
            std::fs::read(&source).unwrap(),
        ))
        .unwrap_or_else(|error| panic!("{own}: {error}"));
        for extension in WORKBOOK_EXTENSIONS {
            for (index, spelling) in SPELLINGS.iter().enumerate() {
                let name = format!("{own}-as-{extension}-{index}.{}", spelling(extension));
                let copy = write_file(dir.path(), &name, std::fs::read(&source).unwrap());
                let csv = csv_text(&copy).unwrap_or_else(|error| panic!("{name}: {error}"));
                assert_eq!(csv, expected, "{name}");
                let info = inspect(&copy, None).unwrap_or_else(|error| panic!("{name}: {error}"));
                assert!(!info.columns.is_empty(), "{name}");
                assert!(!sheet_names(&copy).unwrap().is_empty(), "{name}");
            }
        }
    }
}

#[test]
fn an_html_page_under_a_workbook_extension_is_refused_as_invalid_data() {
    let dir = tempfile::tempdir().unwrap();
    for extension in WORKBOOK_EXTENSIONS {
        for (index, spelling) in SPELLINGS.iter().enumerate() {
            let name = format!("export-{index}.{}", spelling(extension));
            assert_refused_as_not_a_workbook(&write_file(dir.path(), &name, HTML_PAGE));
        }
    }
}

#[test]
fn junk_under_a_workbook_extension_is_refused_as_invalid_data() {
    let dir = tempfile::tempdir().unwrap();
    for extension in WORKBOOK_EXTENSIONS {
        for (index, spelling) in SPELLINGS.iter().enumerate() {
            let name = format!("junk-{index}.{}", spelling(extension));
            assert_refused_as_not_a_workbook(&write_file(dir.path(), &name, b"\x00\x01junk"));
        }
    }
}
