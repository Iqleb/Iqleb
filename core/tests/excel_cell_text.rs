use crate::common;

use super::excel_support::{
    directory_entries, hand_built_sheet, write_hand_built_workbook, write_workbook_with_extras,
};
use common::{convert_to, write_file};
use iqleb_core::{convert, inspect, ConvertOptions, IqlebError, OutputFormat};
use rust_xlsxwriter::Workbook;
use std::path::Path;

#[test]
fn parquet_to_xlsx_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(
        dir.path(),
        "trip.csv",
        "id,name,d\n1,Amina,2024-01-15\n2,Omar,2023-06-01\n",
    );
    let parquet = convert_to(&csv, OutputFormat::Parquet);
    let xlsx = convert_to(&parquet, OutputFormat::Xlsx);
    let info = inspect(&xlsx, None).unwrap();
    assert_eq!(info.row_count, Some(2));
    assert_eq!(info.columns[2].ui_type.to_string(), "date");
    assert_eq!(info.sample[0][1], Some("Amina".to_string()));
}

#[test]
fn xlsx_whitespace_only_text_cells_keep_their_value() {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("spaces.xlsx");
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.write_row(0, 0, ["id", "flag", "note", " "]).unwrap();
    sheet.write_column(1, 0, [1, 2, 3]).unwrap();
    sheet.write_column(1, 1, [" ", "Y", "  "]).unwrap();
    sheet.write_column(1, 2, ["a", "\t", " b "]).unwrap();
    sheet.write_number(1, 3, 10).unwrap();
    sheet.write_string(2, 3, " ").unwrap();
    sheet.write_number(3, 3, 30).unwrap();
    workbook.save(&book).unwrap();

    let jsonl = convert_to(&book, OutputFormat::Jsonl);
    assert_eq!(
        std::fs::read_to_string(&jsonl)
            .unwrap()
            .lines()
            .collect::<Vec<_>>(),
        vec![
            r#"{"id":1,"flag":" ","note":"a","column_4":10}"#,
            r#"{"id":2,"flag":"Y","note":"\t","column_4":null}"#,
            r#"{"id":3,"flag":"  ","note":" b ","column_4":30}"#,
        ]
    );
    let nulls: Vec<Option<u64>> = inspect(&book, None)
        .unwrap()
        .columns
        .iter()
        .map(|c| c.stats.null_count)
        .collect();
    assert_eq!(nulls, vec![Some(0), Some(0), Some(0), Some(1)]);
}

#[test]
fn numfmt_table_covers_builtin_and_custom_date_and_duration_detection() {
    let dir = tempfile::tempdir().unwrap();
    let styles = r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <numFmts count="2">
    <numFmt numFmtId="164" formatCode="yyyy-mm-dd"/>
    <numFmt numFmtId="165" formatCode="[h]:mm:ss"/>
  </numFmts>
  <cellXfs count="5">
    <xf numFmtId="0" fontId="0" fillId="0" borderId="0"/>
    <xf numFmtId="14" fontId="0" fillId="0" borderId="0"/>
    <xf numFmtId="46" fontId="0" fillId="0" borderId="0"/>
    <xf numFmtId="164" fontId="0" fillId="0" borderId="0"/>
    <xf numFmtId="165" fontId="0" fillId="0" borderId="0"/>
  </cellXfs>
</styleSheet>"#;
    let sheet = hand_built_sheet(
        "",
        r#"<row r="1">
             <c r="A1" t="inlineStr"><is><t>plain</t></is></c>
             <c r="B1" t="inlineStr"><is><t>builtin_date</t></is></c>
             <c r="C1" t="inlineStr"><is><t>builtin_duration</t></is></c>
             <c r="D1" t="inlineStr"><is><t>custom_date</t></is></c>
             <c r="E1" t="inlineStr"><is><t>custom_duration</t></is></c>
           </row>
           <row r="2">
             <c r="A2" s="0"><v>45000</v></c>
             <c r="B2" s="1"><v>45000</v></c>
             <c r="C2" s="2"><v>0.5</v></c>
             <c r="D2" s="3"><v>45000</v></c>
             <c r="E2" s="4"><v>0.5</v></c>
           </row>"#,
    );
    let book = write_workbook_with_extras(dir.path(), "numfmt", &sheet, Some(styles), None, None);

    let info = inspect(&book, None).unwrap();
    assert_eq!(info.columns[0].ui_type.to_string(), "integer", "unstyled");
    assert_eq!(info.columns[1].ui_type.to_string(), "date", "builtin id 14");
    assert_eq!(
        info.columns[2].ui_type.to_string(),
        "string",
        "builtin id 46 is a duration, not a date"
    );
    assert_eq!(info.sample[0][2], Some("12:00:00".to_string()));
    assert_eq!(
        info.columns[3].ui_type.to_string(),
        "date",
        "custom yyyy-mm-dd"
    );
    assert_eq!(
        info.columns[4].ui_type.to_string(),
        "string",
        "custom [h]:mm:ss"
    );
    assert_eq!(info.sample[0][4], Some("12:00:00".to_string()));
}

#[test]
fn shared_strings_resolve_rich_text_and_entities_through_a_real_archive() {
    let dir = tempfile::tempdir().unwrap();
    let shared = r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="3" uniqueCount="3">
  <si><t>Amina</t></si>
  <si><r><t>Bold </t></r><r><t>Text</t></r></si>
  <si><t>Tom &amp; Jerry</t></si>
</sst>"#;
    let sheet = hand_built_sheet(
        "",
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>name</t></is></c></row>
           <row r="2"><c r="A2" t="s"><v>0</v></c></row>
           <row r="3"><c r="A3" t="s"><v>1</v></c></row>
           <row r="4"><c r="A4" t="s"><v>2</v></c></row>"#,
    );
    let book = write_workbook_with_extras(dir.path(), "shared", &sheet, None, Some(shared), None);

    let info = inspect(&book, None).unwrap();
    assert_eq!(info.row_count, Some(3));
    assert_eq!(info.sample[0][0], Some("Amina".to_string()));
    assert_eq!(info.sample[1][0], Some("Bold Text".to_string()));
    assert_eq!(info.sample[2][0], Some("Tom & Jerry".to_string()));
}

#[test]
fn inline_string_runs_and_formula_cached_values() {
    let dir = tempfile::tempdir().unwrap();
    let xml = hand_built_sheet(
        "",
        r#"<row r="1">
             <c r="A1" t="inlineStr"><is><t>label</t></is></c>
             <c r="B1" t="inlineStr"><is><t>num</t></is></c>
             <c r="C1" t="inlineStr"><is><t>txt</t></is></c>
           </row>
           <row r="2">
             <c r="A2" t="inlineStr"><is><r><t>Rich </t></r><r><t>Inline</t></r></is></c>
             <c r="B2"><f>1+1</f><v>2</v></c>
             <c r="C2" t="str"><f>"x"&amp;"y"</f><v>xy</v></c>
           </row>
           <row r="3">
             <c r="A3" t="inlineStr"><is><t>plain</t></is></c>
             <c r="B3"><f>2+2</f><v>4</v></c>
             <c r="C3" t="str"><f>"a"&amp;"b"</f><v>ab</v></c>
           </row>"#,
    );
    let book = write_hand_built_workbook(dir.path(), "formulas", &xml);

    let info = inspect(&book, None).unwrap();
    assert_eq!(info.sample[0][0], Some("Rich Inline".to_string()));
    assert_eq!(info.sample[1][0], Some("plain".to_string()));
    assert_eq!(info.columns[1].ui_type.to_string(), "integer");
    assert_eq!(info.sample[0][1], Some("2".to_string()));
    assert_eq!(info.sample[1][1], Some("4".to_string()));
    assert_eq!(info.columns[2].ui_type.to_string(), "string");
    assert_eq!(info.sample[0][2], Some("xy".to_string()));
    assert_eq!(info.sample[1][2], Some("ab".to_string()));
}

#[test]
fn cdata_cell_values_preserve_character_data() {
    let dir = tempfile::tempdir().unwrap();
    let shared = r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="4" uniqueCount="4">
  <si><t>left<![CDATA[ middle ]]>right</t></si>
  <si><t><![CDATA[kept]]></t></si>
  <si><r><t><![CDATA[a &amp; b]]></t></r><rPh sb="0" eb="1"><t><![CDATA[ignored]]></t></rPh><r><t>!</t></r></si>
  <si><t>x</t></si>
</sst>"#;
    let sheet = hand_built_sheet(
        "",
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>inline</t></is></c><c r="B1" t="inlineStr"><is><t>shared</t></is></c><c r="C1" t="inlineStr"><is><t>cached</t></is></c><c r="D1" t="inlineStr"><is><t>number</t></is></c></row>
           <row r="2"><c r="A2" t="inlineStr"><is><t>left<![CDATA[ middle ]]>right</t></is></c><c r="B2" t="s"><v>0</v></c><c r="C2" t="str"><f>"k"</f><v>left<![CDATA[ middle ]]>right</v></c><c r="D2"><v>4<![CDATA[2]]></v></c></row>
           <row r="3"><c r="A3" t="inlineStr"><is><t><![CDATA[kept]]></t></is></c><c r="B3" t="s"><v>1</v></c><c r="C3" t="str"><f>"k"</f><v><![CDATA[kept]]></v></c><c r="D3"><v><![CDATA[42]]></v></c></row>
           <row r="4"><c r="A4" t="inlineStr"><is><r><t><![CDATA[a &amp; b]]></t></r><rPh sb="0" eb="1"><t><![CDATA[ignored]]></t></rPh><r><t>!</t></r></is></c><c r="B4" t="s"><v>2</v></c><c r="C4" t="str"><v><![CDATA[a &amp; b]]></v></c><c r="D4"><v>1</v></c></row>"#,
    );
    let book = write_workbook_with_extras(dir.path(), "cdata", &sheet, None, Some(shared), None);

    let info = inspect(&book, None).unwrap();
    let cell = |row: usize, col: usize| info.sample[row][col].clone();
    assert_eq!(cell(0, 0), Some("left middle right".to_string()));
    assert_eq!(cell(1, 0), Some("kept".to_string()));
    assert_eq!(cell(2, 0), Some("a &amp; b!".to_string()));
    assert_eq!(cell(0, 1), Some("left middle right".to_string()));
    assert_eq!(cell(1, 1), Some("kept".to_string()));
    assert_eq!(cell(2, 1), Some("a &amp; b!".to_string()));
    assert_eq!(cell(0, 2), Some("left middle right".to_string()));
    assert_eq!(cell(1, 2), Some("kept".to_string()));
    assert_eq!(cell(2, 2), Some("a &amp; b".to_string()));
    assert_eq!(cell(0, 3), Some("42".to_string()));
    assert_eq!(cell(1, 3), Some("42".to_string()));

    let jsonl = convert_to(&book, OutputFormat::Jsonl);
    let lines: Vec<String> = std::fs::read_to_string(&jsonl)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(
        lines[0],
        r#"{"inline":"left middle right","shared":"left middle right","cached":"left middle right","number":42}"#
    );
    assert_eq!(
        lines[1],
        r#"{"inline":"kept","shared":"kept","cached":"kept","number":42}"#
    );
}

#[test]
fn excel_escapes_decode_after_xml_character_references_are_assembled() {
    let dir = tempfile::tempdir().unwrap();
    let cr = r"A\rB";
    let literal = "A_x000D_B";
    let cases: [(&str, &str); 14] = [
        ("A_x000D_B", cr),
        ("A&#95;x000D_B", cr),
        ("A_&#120;000D_B", cr),
        ("A_x&#48;00D_B", cr),
        ("A_x000&#x44;_B", cr),
        ("A_x000D&#x5F;B", cr),
        ("A&#x5f;x000&#68;&#95;B", cr),
        ("A_x005F_x000D_B", literal),
        ("A&#95;x005F_x000D_B", literal),
        ("A_x005&#x46;_x000D_B", literal),
        ("A_x005F&#95;x000D_B", literal),
        ("A_x005F_x000D&#95;B", literal),
        ("a &amp; b_x000D_", r"a & b\r"),
        ("_x0041_&#95;x0042_", "AB"),
    ];
    let shared_items: String = cases
        .iter()
        .map(|(raw, _)| format!("<si><t>{raw}</t></si>"))
        .collect();
    let shared = format!(
        r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="16" uniqueCount="16">{shared_items}<si><r><t>_x00</t></r><r><t>0D_</t></r></si><si><r><t>_x000</t></r><r><t>D_</t></r></si></sst>"#
    );
    let mut rows = String::from(
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>inline</t></is></c><c r="B1" t="inlineStr"><is><t>shared</t></is></c><c r="C1" t="inlineStr"><is><t>cached</t></is></c></row>"#,
    );
    for (i, (raw, _)) in cases.iter().enumerate() {
        let r = i + 2;
        rows.push_str(&format!(
            r#"<row r="{r}"><c r="A{r}" t="inlineStr"><is><t>{raw}</t></is></c><c r="B{r}" t="s"><v>{i}</v></c><c r="C{r}" t="str"><f>"k"</f><v>{raw}</v></c></row>"#
        ));
    }
    let r = cases.len() + 2;
    rows.push_str(&format!(
        r#"<row r="{r}"><c r="A{r}" t="inlineStr"><is><r><t>_x00</t></r><r><t>0D_</t></r></is></c><c r="B{r}" t="s"><v>14</v></c><c r="C{r}" t="str"><v>x</v></c></row>"#
    ));
    let r = r + 1;
    rows.push_str(&format!(
        r#"<row r="{r}"><c r="A{r}" t="inlineStr"><is><r><t>_x000</t></r><r><t>D_</t></r></is></c><c r="B{r}" t="s"><v>15</v></c><c r="C{r}" t="str"><v>y</v></c></row>"#
    ));
    let sheet = hand_built_sheet("", &rows);
    let book = write_workbook_with_extras(dir.path(), "escapes", &sheet, None, Some(&shared), None);

    let info = inspect(&book, None).unwrap();
    let expected_cr = Some("A\rB".to_string());
    assert_eq!(info.sample[0][0], expected_cr);
    assert_eq!(info.sample[1][1], expected_cr);
    assert_eq!(info.sample[2][2], expected_cr);

    let jsonl = convert_to(&book, OutputFormat::Jsonl);
    let lines: Vec<String> = std::fs::read_to_string(&jsonl)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect();
    for (i, (_, expected)) in cases.iter().enumerate() {
        assert_eq!(
            lines[i],
            format!(r#"{{"inline":"{expected}","shared":"{expected}","cached":"{expected}"}}"#),
            "case {i}"
        );
    }
    let split = cases.len();
    assert_eq!(
        lines[split],
        r#"{"inline":"_x000D_","shared":"_x000D_","cached":"x"}"#
    );
    assert_eq!(
        lines[split + 1],
        r#"{"inline":"_x000D_","shared":"_x000D_","cached":"y"}"#
    );
}

#[test]
fn boolean_and_error_cells_convert() {
    let dir = tempfile::tempdir().unwrap();
    let xml = hand_built_sheet(
        "",
        r#"<row r="1"><c t="inlineStr"><is><t>flag</t></is></c><c t="inlineStr"><is><t>err</t></is></c></row>
           <row r="2"><c t="b"><v>1</v></c><c t="e"><v>#DIV/0!</v></c></row>
           <row r="3"><c t="b"><v>0</v></c><c t="e"><v>#N/A</v></c></row>"#,
    );
    let book = write_hand_built_workbook(dir.path(), "bool_err", &xml);

    let info = inspect(&book, None).unwrap();
    assert_eq!(info.columns[0].ui_type.to_string(), "boolean");
    assert_eq!(info.sample[0][0], Some("true".to_string()));
    assert_eq!(info.sample[1][0], Some("false".to_string()));
    assert_eq!(info.sample[0][1], None);
    assert_eq!(info.sample[1][1], None);
}

#[test]
fn xlsx_boolean_values_and_missing_cells_preserve_meaning() {
    let dir = tempfile::tempdir().unwrap();
    let xml = hand_built_sheet(
        "",
        r#"<row r="1"><c t="inlineStr"><is><t>flag</t></is></c></row>
           <row r="2"><c t="b"><v>1</v></c></row>
           <row r="3"><c t="b"><v>0</v></c></row>
           <row r="4"><c t="b"></c></row>
           <row r="5"><c t="b"/></row>
           <row r="6"><c t="b"><f>1=1</f><v>1</v></c></row>"#,
    );
    let book = write_hand_built_workbook(dir.path(), "booleans", &xml);
    let info = inspect(&book, None).unwrap();
    let expected = vec![
        vec![Some("true".to_string())],
        vec![Some("false".to_string())],
        vec![None],
        vec![None],
        vec![Some("true".to_string())],
    ];
    assert_eq!(info.columns[0].ui_type.to_string(), "boolean");
    assert_eq!(info.sample, expected);
    let csv = convert_to(&book, OutputFormat::Csv);
    assert_eq!(
        std::fs::read_to_string(csv).unwrap(),
        "flag\ntrue\nfalse\n\"\"\n\"\"\ntrue\n"
    );
    for to in [OutputFormat::Json, OutputFormat::Parquet] {
        let output = convert_to(&book, to);
        let converted = inspect(&output, None).unwrap();
        assert_eq!(converted.columns[0].ui_type.to_string(), "boolean");
        assert_eq!(converted.sample, expected, "{to:?}");
        if to == OutputFormat::Json {
            let value: serde_json::Value =
                serde_json::from_slice(&std::fs::read(output).unwrap()).unwrap();
            assert_eq!(
                value,
                serde_json::json!([
                    {"flag": true}, {"flag": false}, {"flag": null},
                    {"flag": null}, {"flag": true}
                ])
            );
        }
    }
}

#[test]
fn xlsx_boolean_invalid_tokens_are_refused() {
    for value_xml in [
        "<v>true</v>",
        "<v>TRUE</v>",
        "<v>True</v>",
        "<v>false</v>",
        "<v>FALSE</v>",
        "<v>2</v>",
        "<v>-1</v>",
        "<v>1.0</v>",
        "<v>garbage</v>",
        "<v> 1 </v>",
        "<v> </v>",
        "<v></v>",
        "<v/>",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let xml = hand_built_sheet(
            "",
            &format!(
                r#"<row r="1"><c t="inlineStr"><is><t>flag</t></is></c></row>
                   <row r="2"><c t="b">{value_xml}</c></row>"#
            ),
        );
        let book = write_hand_built_workbook(dir.path(), "invalid_boolean", &xml);
        assert_invalid_boolean_preserves_outputs(&book, dir.path());
    }
}

#[test]
fn xlsx_boolean_late_invalid_token_preserves_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let mut rows = String::from(r#"<row r="1"><c t="inlineStr"><is><t>flag</t></is></c></row>"#);
    for row in 2..9000 {
        rows.push_str(&format!(r#"<row r="{row}"><c t="b"><v>1</v></c></row>"#));
    }
    rows.push_str(r#"<row r="9000"><c t="b"><f>1=1</f><v>TRUE</v></c></row>"#);
    let book = write_hand_built_workbook(
        dir.path(),
        "late_invalid_boolean",
        &hand_built_sheet("", &rows),
    );
    assert_invalid_boolean_preserves_outputs(&book, dir.path());
}

fn assert_invalid_boolean_preserves_outputs(book: &Path, dir: &Path) {
    let assert_error = |error: IqlebError| {
        assert_eq!(error.kind(), "invalid-data");
        assert!(error.to_string().contains("boolean cell value"), "{error}");
        match error {
            IqlebError::InvalidData { path, .. } => assert_eq!(path, book.display().to_string()),
            other => panic!("unexpected error: {other}"),
        }
    };
    assert_error(inspect(book, None).expect_err("invalid boolean must fail inspection"));
    for to in [OutputFormat::Csv, OutputFormat::Json, OutputFormat::Parquet] {
        let output = dir.join(format!("out.{}", to.extension()));
        let options = ConvertOptions {
            to,
            ..Default::default()
        };
        for existing in [false, true] {
            let prior = b"preserve destination\x00\xff";
            if existing {
                std::fs::write(&output, prior).unwrap();
            }
            let before = directory_entries(dir);
            assert_error(
                convert(book, &output, &options, |_| {})
                    .expect_err("invalid boolean must fail conversion"),
            );
            assert_eq!(directory_entries(dir), before);
            if existing {
                assert_eq!(std::fs::read(&output).unwrap(), prior);
            } else {
                assert!(!output.exists());
            }
        }
    }
}
