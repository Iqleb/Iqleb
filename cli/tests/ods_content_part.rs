use crate::common::{run_in, stderr_of, stdout_of};
use crate::ods_namespace_prefixes::write_ods_content;

const NO_TABLES: &str = r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" office:version="1.2"><office:body><office:spreadsheet></office:spreadsheet></office:body></office:document-content>"#;

const DAMAGED: [(&str, &[u8], &str); 6] = [
    ("empty.ods", b"", "the part is empty"),
    ("blank.ods", b" \n\t\r\n", "the part is empty"),
    ("bomonly.ods", b"\xEF\xBB\xBF", "the part is empty"),
    ("nul-byte.ods", b"\0", "the part is not an XML document"),
    (
        "garbage.ods",
        b"not xml at all",
        "the part is not an XML document",
    ),
    (
        "text.ods",
        b"\xEF\xBB\xBFplain text",
        "the part is not an XML document",
    ),
];

fn commands(name: &str) -> [Vec<&str>; 5] {
    [
        vec![
            "convert", name, "--to", "csv", "--sheet", "1", "-o", "o.csv",
        ],
        vec![
            "convert", name, "--to", "csv", "--sheet", "B", "-o", "o.csv",
        ],
        vec!["convert", name, "--to", "csv", "--sheet", "all"],
        vec!["inspect", name, "--sheet", "1"],
        vec!["inspect", name, "--list-sheets"],
    ]
}

#[test]
fn every_sheet_path_names_the_file_and_the_damaged_content_part() {
    for (name, content, problem) in DAMAGED {
        let dir = tempfile::tempdir().unwrap();
        write_ods_content(&dir.path().join(name), content);
        let expected = format!("Failed while reading '{name}': content.xml: {problem}");
        for args in commands(name) {
            let output = run_in(dir.path(), &args);
            assert_eq!(output.status.code(), Some(1), "{args:?}");
            let stderr = stderr_of(&output);
            assert!(stderr.contains(&expected), "{args:?}: {stderr}");
            assert!(!stderr.contains("Sheet index"), "{args:?}: {stderr}");
            assert!(!stderr.contains("has no sheets"), "{args:?}: {stderr}");
            assert!(!stdout_of(&output).contains("(none)"), "{args:?}");
        }
    }
}

#[test]
fn json_carries_the_damaged_content_part_message() {
    for (name, content, problem) in DAMAGED {
        let dir = tempfile::tempdir().unwrap();
        write_ods_content(&dir.path().join(name), content);
        let expected = format!("Failed while reading '{name}': content.xml: {problem}");
        for args in [
            vec!["convert", name, "--to", "csv", "--sheet", "1", "--json"],
            vec!["convert", name, "--to", "csv", "--sheet", "all", "--json"],
            vec!["inspect", name, "--sheet", "1", "--json"],
            vec!["inspect", name, "--list-sheets", "--json"],
        ] {
            let output = run_in(dir.path(), &args);
            assert_eq!(output.status.code(), Some(1), "{args:?}");
            let text = format!("{}{}", stdout_of(&output), stderr_of(&output));
            assert!(text.contains(&expected), "{args:?}: {text}");
            assert!(!text.contains("Sheet index"), "{args:?}: {text}");
        }
    }
}

#[test]
fn a_workbook_without_tables_keeps_its_messages_and_exit_codes() {
    let dir = tempfile::tempdir().unwrap();
    write_ods_content(&dir.path().join("none.ods"), NO_TABLES.as_bytes());
    let expected = [
        "Sheet index 1 is out of range — this workbook has 0 sheets.",
        "Sheet 'B' not found. This workbook contains: .",
        "'none.ods' has no sheets.",
        "Sheet index 1 is out of range — this workbook has 0 sheets.",
        "",
    ];
    for (args, message) in commands("none.ods").into_iter().zip(expected) {
        let output = run_in(dir.path(), &args);
        if message.is_empty() {
            assert!(output.status.success(), "{args:?}");
            assert!(stdout_of(&output).contains("sheets:   (none)"));
        } else {
            assert_eq!(output.status.code(), Some(1), "{args:?}");
            assert!(stderr_of(&output).contains(message), "{args:?}");
        }
    }
}
