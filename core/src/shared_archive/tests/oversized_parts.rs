use super::support::*;

fn oversized(part: &str) -> (Vec<u8>, Vec<u8>) {
    let filler = " ".repeat(70 * 1024 * 1024);
    let styles = BOOK_STYLES.replace("<cellXfs", &format!("{filler}<cellXfs"));
    let strings = strings_part("x").replace("<si>", &format!("{filler}<si>"));
    match part {
        "styles" => (styles.into_bytes(), strings_part("x").into_bytes()),
        _ => (BOOK_STYLES.as_bytes().to_vec(), strings.into_bytes()),
    }
}

#[test]
fn an_oversized_part_is_refused_for_every_sheet_job_with_the_unshared_text() {
    for (part, wording) in [("styles", "xl/styles.xml"), ("strings", "text table")] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("book.xlsx");
        let (styles, strings) = oversized(part);
        write_styled_book(&path, 3, &styles, &strings);
        let separate = fan_out_outputs(&path, 3, false);
        let shared = fan_out_outputs(&path, 3, true);
        assert_eq!(shared, separate, "{part}");
        for output in shared {
            assert!(output.unwrap_err().contains(wording), "{part}");
        }
    }
}
