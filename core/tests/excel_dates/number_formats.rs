use super::super::excel_support::{hand_built_sheet, write_workbook_with_extras};
use super::support::*;
use crate::common;
use common::convert_to;
use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};
use rust_xlsxwriter::{Format, Workbook};

#[test]
fn an_unreadable_date_value_in_a_short_sheet_names_the_workbook() {
    let dir = tempfile::tempdir().unwrap();
    let book = day_and_start(dir.path(), "broken", "not-a-date", "06:00:00", true);

    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let error = convert(&book, &dir.path().join("out.csv"), &options, |_| {}).unwrap_err();
    let message = error.to_string();
    assert!(message.contains(&book.display().to_string()), "{message}");
    assert!(message.contains("not-a-date"), "{message}");
    assert!(inspect(&book, None)
        .unwrap_err()
        .to_string()
        .contains(&book.display().to_string()));
}

#[test]
fn xlsx_fill_characters_remain_numeric() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("fill.xlsx");
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    let codes = [
        "0*m", "0*s", "0*d", "0*h", "0*y", "0*x", "0\\m", "0\"m\"", "0_m",
    ];
    for (col, code) in codes.iter().enumerate() {
        let col = col as u16;
        sheet.write_string(0, col, format!("c{col}")).unwrap();
        sheet
            .write_number_with_format(1, col, 42.0, &Format::new().set_num_format(*code))
            .unwrap();
    }
    let date_col = codes.len() as u16;
    sheet.write_string(0, date_col, "date").unwrap();
    sheet
        .write_number_with_format(
            1,
            date_col,
            42.0,
            &Format::new().set_num_format("yyyy-mm-dd"),
        )
        .unwrap();
    workbook.save(&input).unwrap();

    let info = inspect(&input, None).unwrap();
    for (col, code) in codes.iter().enumerate() {
        assert_eq!(info.columns[col].ui_type.to_string(), "integer", "{code}");
        assert_eq!(info.sample[0][col], Some("42".to_string()), "{code}");
    }
    assert_eq!(info.columns[codes.len()].ui_type.to_string(), "date");

    let output = convert_to(&input, OutputFormat::Jsonl);
    let row: serde_json::Value =
        serde_json::from_str(std::fs::read_to_string(output).unwrap().trim()).unwrap();
    for col in 0..codes.len() {
        assert_eq!(
            row[format!("c{col}")],
            serde_json::json!(42),
            "{}",
            codes[col]
        );
    }
    assert_eq!(row["date"], serde_json::json!("1900-02-11"));
}

#[test]
fn raw_xml_line_endings_normalize_to_lf_in_every_string_path() {
    let dir = tempfile::tempdir().unwrap();
    let cases: [(&str, &str); 6] = [
        ("A\r\nB", r"A\nB"),
        ("A\rB", r"A\nB"),
        ("A\nB", r"A\nB"),
        ("A&#13;B", r"A\rB"),
        ("A_x000D_B", r"A\rB"),
        ("A\r\n&#13;\r\nB", r"A\n\r\nB"),
    ];
    let shared_items: String = cases
        .iter()
        .map(|(raw, _)| format!("<si><t>{raw}</t></si>"))
        .collect();
    let shared = format!(
        r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="8" uniqueCount="8">{shared_items}<si><r><t>A&#13;</t></r><r><t>
B</t></r></si><si><r><t>A
</t></r><r><t>
B</t></r></si></sst>"#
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
    rows.push_str(
        "<row r=\"8\"><c r=\"A8\" t=\"inlineStr\"><is><r><t>A&#13;</t></r><r><t>\nB</t></r></is></c><c r=\"B8\" t=\"s\"><v>6</v></c><c r=\"C8\" t=\"str\"><v>x</v></c></row>\
         <row r=\"9\"><c r=\"A9\" t=\"inlineStr\"><is><r><t>A\r</t></r><r><t>\nB</t></r></is></c><c r=\"B9\" t=\"s\"><v>7</v></c><c r=\"C9\" t=\"str\"><v>y</v></c></row>",
    );
    let sheet = hand_built_sheet("", &rows);
    let book = write_workbook_with_extras(dir.path(), "eol", &sheet, None, Some(&shared), None);

    let info = inspect(&book, None).unwrap();
    assert_eq!(info.sample[0][0], Some("A\nB".to_string()));
    assert_eq!(info.sample[1][1], Some("A\nB".to_string()));
    assert_eq!(info.sample[0][2], Some("A\nB".to_string()));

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
    assert_eq!(
        lines[6],
        r#"{"inline":"A\r\nB","shared":"A\r\nB","cached":"x"}"#
    );
    assert_eq!(
        lines[7],
        r#"{"inline":"A\n\nB","shared":"A\n\nB","cached":"y"}"#
    );
}

fn styles_for(codes: &[&str], ids: &[u32]) -> String {
    let num_fmts: String = codes
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let code = c.replace('"', "&quot;");
            format!(r#"<numFmt numFmtId="{}" formatCode="{code}"/>"#, 164 + i)
        })
        .collect();
    let xfs: String = ids
        .iter()
        .map(|id| format!(r#"<xf numFmtId="{id}"/>"#))
        .collect();
    format!(
        r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><numFmts count="{}">{num_fmts}</numFmts><cellXfs count="{}">{xfs}</cellXfs></styleSheet>"#,
        codes.len(),
        ids.len()
    )
}

#[test]
fn thai_builtin_ids_read_like_their_latin_counterparts() {
    let dir = tempfile::tempdir().unwrap();
    let pairs = [
        (71, 14),
        (72, 15),
        (73, 16),
        (74, 17),
        (75, 20),
        (76, 21),
        (77, 22),
        (78, 45),
        (79, 46),
        (80, 47),
        (81, 14),
    ];
    for (thai, latin) in pairs {
        let styles = styles_for(&[], &[thai, latin]);
        for serials in [&["45306.5", "1.5"][..], &["45306", "1"][..]] {
            let thai_book = styled_column(dir.path(), "thai", &styles, 0, serials, false);
            let latin_book = styled_column(dir.path(), "latin", &styles, 1, serials, false);
            assert_eq!(csv_of(&thai_book), csv_of(&latin_book), "id {thai}");
            assert_eq!(
                inspect(&thai_book, None).unwrap().columns[0].ui_type,
                inspect(&latin_book, None).unwrap().columns[0].ui_type,
                "id {thai}"
            );
        }
    }
    let styles = styles_for(&[], &[71, 77]);
    let whole = styled_column(dir.path(), "whole", &styles, 0, &["45306"], false);
    assert_eq!(csv_of(&whole), "d\n2024-01-15\n");
    let fractional = styled_column(dir.path(), "fractional", &styles, 0, &["45306.5"], false);
    assert_eq!(csv_of(&fractional), "d\n2024-01-15T12:00:00\n");
    assert_eq!(
        inspect(&fractional, None).unwrap().columns[0]
            .ui_type
            .to_string(),
        "timestamp"
    );
    let elapsed = styled_column(
        dir.path(),
        "elapsed",
        &styles_for(&[], &[79]),
        0,
        &["1.5"],
        false,
    );
    assert_eq!(csv_of(&elapsed), "d\n36:00:00\n");
}

#[test]
fn era_and_weekday_only_custom_formats_are_dates() {
    let dir = tempfile::tempdir().unwrap();
    for code in [
        "aaa",
        "aaaa",
        "e",
        "ee",
        "gg",
        "ggg",
        "A/P",
        "[$-411]ggge",
        "[Red]aaa",
    ] {
        let styles = styles_for(&[code], &[164]);
        let book = styled_column(dir.path(), "era", &styles, 0, &["45306", "45306.5"], false);
        assert_eq!(
            csv_of(&book),
            "d\n2024-01-15T00:00:00\n2024-01-15T12:00:00\n",
            "{code}"
        );
    }
}

#[test]
fn number_formats_with_era_letters_hidden_from_the_scanner_stay_numbers() {
    let dir = tempfile::tempdir().unwrap();
    for code in [
        "0 \"gg\"",
        "0 \"aaa\"",
        "[Red]0.00",
        "\\e0",
        "\\g\\g0",
        "0.00E+00",
        "0.0e-0",
        "General",
        "[$-409]General",
        "[>=100]0;0",
        "0 aaa",
        "#,##0 e",
        "aaa0",
        "0A/P",
    ] {
        let styles = styles_for(&[code], &[164]);
        let book = styled_column(dir.path(), "plain", &styles, 0, &["45306.5"], false);
        assert_eq!(csv_of(&book), "d\n45306.5\n", "{code}");
    }
}
