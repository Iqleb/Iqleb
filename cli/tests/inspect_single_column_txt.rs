use crate::common::{inspect_json, run_on, stderr_of, stdout_of, write_file};

const IDS: &str = "id\nA100\nA101\nA102\n";
const PROSE: &str = "Dear team\nThe quarterly meeting moved to Monday\n";

#[test]
fn inspect_reports_a_single_column_list_as_a_table_with_the_warning() {
    let dir = tempfile::tempdir().unwrap();
    let ids = write_file(dir.path(), "ids.txt", IDS);
    let json = inspect_json(&ids);
    assert_eq!(json["family"], "tabular");
    assert_eq!(json["rowCount"], 3);
    assert_eq!(json["columns"][0]["name"], "id");
    let text = run_on(&["inspect"], &ids);
    assert!(text.status.success());
    assert!(stderr_of(&text).contains("doesn't look like tabular data"));
    assert!(stdout_of(&text).contains("id"));
}

#[test]
fn inspect_reports_prose_and_a_list_with_a_stray_delimiter_as_documents() {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in [("memo.txt", PROSE), ("stray.txt", "a,b\nc\nd\n")] {
        let input = write_file(dir.path(), name, text);
        assert_eq!(inspect_json(&input)["family"], "document", "{name}");
    }
}
