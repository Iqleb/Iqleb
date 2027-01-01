use super::support::*;
use crate::common;
use common::convert_to;
use iqleb_core::OutputFormat;

#[test]
fn ods_whitespace_only_text_cells_keep_their_value() {
    let dir = tempfile::tempdir().unwrap();
    let ods = ods_with_content(
        dir.path(),
        "spaces.ods",
        &[
            ("<text:p>joined</text:p>", "<text:p><text:s/></text:p>"),
            (
                r#"office:value-type="float" office:value="2" calcext:value-type="float"><text:p>2</text:p>"#,
                r#"office:value-type="string" calcext:value-type="string"><text:p><text:s/></text:p>"#,
            ),
            ("<text:p>Amina</text:p>", "<text:p><text:s/></text:p>"),
            ("<text:p>Omar</text:p>", "<text:p/>"),
            (
                "<text:p>Layla</text:p>",
                r#"<text:p><text:s text:c="2"/></text:p>"#,
            ),
        ],
    );

    let jsonl = convert_to(&ods, OutputFormat::Jsonl);
    assert_eq!(
        std::fs::read_to_string(&jsonl)
            .unwrap()
            .lines()
            .collect::<Vec<_>>(),
        vec![
            r#"{"id":1,"score":10.5,"name":" ","column_4":"2024-01-15"}"#,
            r#"{"id":null,"score":20.25,"name":null,"column_4":"2023-06-01"}"#,
            r#"{"id":3,"score":30.0,"name":"  ","column_4":"2022-11-30"}"#,
        ]
    );
}

#[test]
fn ods_text_cells_keep_tabs_and_line_breaks_and_skip_anchored_shapes() {
    let dir = tempfile::tempdir().unwrap();
    let picture = r#"<text:p>name</text:p><draw:frame svg:width="2cm" svg:height="1cm" table:end-cell-address="people.C1"><draw:image xlink:href="Pictures/logo.png"><text:p/></draw:image><svg:title>Logo</svg:title><svg:desc>Company logo</svg:desc></draw:frame>"#;
    let text_box = r#"<text:p>Q3 revenue</text:p><draw:custom-shape svg:width="3cm" svg:height="1cm" table:end-cell-address="people.C4"><text:p>Draft</text:p><draw:enhanced-geometry draw:type="rectangle"/></draw:custom-shape>"#;
    let ods = ods_with_content(
        dir.path(),
        "breaks.ods",
        &[
            ("<text:p>name</text:p>", picture),
            ("<text:p>Amina</text:p>", "<text:p>a<text:tab/>b</text:p>"),
            (
                "<text:p>Omar</text:p>",
                "<text:p>line1<text:line-break/>line2</text:p>",
            ),
            ("<text:p>Layla</text:p>", text_box),
        ],
    );

    let jsonl = convert_to(&ods, OutputFormat::Jsonl);
    assert_eq!(
        std::fs::read_to_string(&jsonl)
            .unwrap()
            .lines()
            .collect::<Vec<_>>(),
        vec![
            r#"{"id":1,"score":10.5,"name":"a\tb","joined":"2024-01-15"}"#,
            r#"{"id":2,"score":20.25,"name":"line1\nline2","joined":"2023-06-01"}"#,
            r#"{"id":3,"score":30.0,"name":"Q3 revenue","joined":"2022-11-30"}"#,
        ]
    );
}

#[test]
fn ods_a_tab_only_text_cell_keeps_its_tab() {
    let dir = tempfile::tempdir().unwrap();
    let ods = ods_with_content(
        dir.path(),
        "tab.ods",
        &[("<text:p>Omar</text:p>", "<text:p><text:tab/></text:p>")],
    );

    let jsonl = convert_to(&ods, OutputFormat::Jsonl);
    assert_eq!(
        std::fs::read_to_string(&jsonl).unwrap().lines().nth(1),
        Some(r#"{"id":2,"score":20.25,"name":"\t","joined":"2023-06-01"}"#)
    );
}

#[test]
fn ods_text_markup_leaves_a_cell_calamine_read_differently_alone() {
    let dir = tempfile::tempdir().unwrap();
    let ods = ods_with_content(
        dir.path(),
        "typed.ods",
        &[(
            r#"office:value-type="float" office:value="2" calcext:value-type="float"><text:p>2</text:p>"#,
            r#"office:value-type="string" office:value="2" calcext:value-type="string"><text:p>2<text:tab/>x</text:p>"#,
        )],
    );

    let jsonl = convert_to(&ods, OutputFormat::Jsonl);
    assert_eq!(
        std::fs::read_to_string(&jsonl).unwrap().lines().nth(1),
        Some(r#"{"id":2,"score":20.25,"name":"Omar","joined":"2023-06-01"}"#)
    );
}
