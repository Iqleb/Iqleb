use crate::common::options::options_for;
use iqleb_core::{convert, ConvertOptions, CsvOptions, OutputFormat, SheetSelector};
use std::path::{Path, PathBuf};

const SUMMARY_CSV: &str = "id_text,name,count,ratio,flag,day,stamp,note,amount,empty_col
00123,علي أحمد,123456789012,1.5,true,2024-01-15,2024-01-15T10:30:05,\"line1
line2, \"\"quoted\"\"\",12.5,
007,Zoë ☃ 日本,-42,0.07,false,2024-02-29,1999-12-31T23:59:59,plain,0.07,
0,,0,,true,,,,,
";

const SUMMARY_ALL_STRINGS_JSONL: &str = r#"{"id_text":"00123","name":"علي أحمد","count":"123456789012","ratio":"1.5","flag":"TRUE","day":"2024-01-15","stamp":"2024-01-15 10:30:05","note":"line1\nline2, \"quoted\"","amount":"12.5","empty_col":null}
{"id_text":"007","name":"Zoë ☃ 日本","count":"-42","ratio":"0.07","flag":"FALSE","day":"2024-02-29","stamp":"1999-12-31 23:59:59","note":"plain","amount":"0.07","empty_col":null}
{"id_text":"0","name":null,"count":"0","ratio":null,"flag":"TRUE","day":null,"stamp":null,"note":null,"amount":null,"empty_col":null}
"#;

const PYARROW_JSONL: &str = r#"{"id":1,"big":9007199254740993,"txt":"00123","dec":"12.50","ts":"2024-01-15T10:30:05.123456","day":"2024-01-01","f":1.5,"flag":true,"cat":"a"}
{"id":2,"big":-9223372036854775808,"txt":"","dec":"0.07","ts":null,"day":"2024-02-29","f":null,"flag":null,"cat":"b"}
{"id":3,"big":null,"txt":"علي","dec":null,"ts":"1969-12-31T23:59:59","day":null,"f":-0.25,"flag":false,"cat":"a"}
"#;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/producer-interop")
        .join(name)
}

fn converted(name: &str, options: ConvertOptions) -> String {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out");
    convert(&fixture(name), &output, &options, |_| {})
        .unwrap_or_else(|error| panic!("{name}: {error}"));
    std::fs::read_to_string(output).unwrap()
}

#[test]
fn libreoffice_workbooks_convert_the_named_and_the_first_visible_sheet_to_the_manifest_values() {
    for name in ["libreoffice-24.2.xlsx", "libreoffice-24.2.ods"] {
        for sheet in [Some(SheetSelector::Name("Summary".into())), None] {
            let options = ConvertOptions {
                to: OutputFormat::Csv,
                sheet: sheet.clone(),
                ..Default::default()
            };
            assert_eq!(converted(name, options), SUMMARY_CSV, "{name} {sheet:?}");
        }
    }
}

#[test]
fn a_libreoffice_csv_read_as_all_strings_keeps_every_cell_text_as_written() {
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        csv: CsvOptions {
            all_strings: true,
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(
        converted("libreoffice-24.2-summary.csv", options),
        SUMMARY_ALL_STRINGS_JSONL
    );
}

#[test]
fn pyarrow_parquet_and_lz4_feather_convert_to_the_manifest_values() {
    for name in ["pyarrow-18.1.0.parquet", "pyarrow-18.1.0-lz4.feather"] {
        let options = options_for(OutputFormat::Jsonl);
        assert_eq!(converted(name, options), PYARROW_JSONL, "{name}");
    }
}
