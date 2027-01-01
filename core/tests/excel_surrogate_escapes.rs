use super::excel_support::{hand_built_sheet, jsonl_of, write_workbook_with_extras};

#[test]
fn surrogate_pair_escapes_decode_in_every_string_kind() {
    let dir = tempfile::tempdir().unwrap();
    let cases: [(&str, &str); 16] = [
        ("_xD83D__xDE00_", "😀"),
        ("a_xD83D__xDE00_b", "a😀b"),
        ("_xd83d__xde00_", "😀"),
        ("_xD83D__xDE00__xD83D__xDE00_", "😀😀"),
        ("_x0041__xD83D__xDE00_", "A😀"),
        ("_xD83D_", "_xD83D_"),
        ("_xDE00__xD83D_", "_xDE00__xD83D_"),
        ("_xD83D__x0041__xDE00_", "_xD83D_A_xDE00_"),
        ("_x005F_x0041_", "_x0041_"),
        ("_xD800__xDC00_", "\u{10000}"),
        ("_xDBFF__xDFFF_", "\u{10FFFF}"),
        ("_xD7FF__xDC00_", "\u{D7FF}_xDC00_"),
        ("_xDBFF__xE000_", "_xDBFF_\u{E000}"),
        ("_xD83D__xD83D__xDE00_", "_xD83D_😀"),
        ("_xD83D__xE000_", "_xD83D_\u{E000}"),
        ("_xD800__xDBFF_", "_xD800__xDBFF_"),
    ];
    let shared_items: String = cases
        .iter()
        .map(|(raw, _)| format!("<si><t>{raw}</t></si>"))
        .collect();
    let shared = format!(
        r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="17" uniqueCount="17">{shared_items}<si><r><t>_xD83D_</t></r><r><t>_xDE00_</t></r></si></sst>"#
    );
    let mut rows = String::from(
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>_xD83D__xDE00_</t></is></c><c r="B1" t="inlineStr"><is><t>shared</t></is></c><c r="C1" t="inlineStr"><is><t>cached</t></is></c></row>"#,
    );
    for (i, (raw, _)) in cases.iter().enumerate() {
        let r = i + 2;
        rows.push_str(&format!(
            r#"<row r="{r}"><c r="A{r}" t="inlineStr"><is><t>{raw}</t></is></c><c r="B{r}" t="s"><v>{i}</v></c><c r="C{r}" t="str"><f>"k"</f><v>{raw}</v></c></row>"#
        ));
    }
    let split = cases.len();
    let r = split + 2;
    rows.push_str(&format!(
        r#"<row r="{r}"><c r="A{r}" t="inlineStr"><is><r><t>_xD83D_</t></r><r><t>_xDE00_</t></r></is></c><c r="B{r}" t="s"><v>{split}</v></c><c r="C{r}" t="str"><v>x</v></c></row>"#
    ));
    let sheet = hand_built_sheet("", &rows);
    let book = write_workbook_with_extras(dir.path(), "pairs", &sheet, None, Some(&shared), None);

    let lines = jsonl_of(&book, dir.path());
    for (i, (_, expected)) in cases.iter().enumerate() {
        assert_eq!(
            lines[i],
            format!(r#"{{"😀":"{expected}","shared":"{expected}","cached":"{expected}"}}"#),
            "case {i}"
        );
    }
    assert_eq!(
        lines[split],
        r#"{"😀":"_xD83D__xDE00_","shared":"_xD83D__xDE00_","cached":"x"}"#
    );
}

#[test]
fn an_escape_without_its_closing_underscore_stays_literal() {
    let dir = tempfile::tempdir().unwrap();
    let cases: [(&str, &str); 4] = [
        ("_x0041X", "_x0041X"),
        ("_xD83DxDE00_", "_xD83DxDE00_"),
        ("_xD83D__xDE00X", "_xD83D__xDE00X"),
        ("_x0041_", "A"),
    ];
    let mut rows =
        String::from(r#"<row r="1"><c r="A1" t="inlineStr"><is><t>h</t></is></c></row>"#);
    for (i, (raw, _)) in cases.iter().enumerate() {
        let r = i + 2;
        rows.push_str(&format!(
            r#"<row r="{r}"><c r="A{r}" t="inlineStr"><is><t>{raw}</t></is></c></row>"#
        ));
    }
    let sheet = hand_built_sheet("", &rows);
    let book = write_workbook_with_extras(dir.path(), "terminators", &sheet, None, None, None);

    let lines = jsonl_of(&book, dir.path());
    for (i, (_, expected)) in cases.iter().enumerate() {
        assert_eq!(lines[i], format!(r#"{{"h":"{expected}"}}"#), "case {i}");
    }
}
