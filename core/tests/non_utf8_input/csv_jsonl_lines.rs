use iqleb_core::{convert, CodePage, ConvertOptions, CsvOptions, InputEncoding, OutputFormat};

use super::support::*;
use crate::common::write_file;

#[test]
fn a_bad_byte_after_the_inference_sample_still_names_its_line() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = b"id,name\n".to_vec();
    for id in 1..=12_000 {
        if id == 11_000 {
            bytes.extend(b"11000,Zo");
            bytes.push(0xEB);
            bytes.extend(b"\n");
        } else {
            bytes.extend(format!("{id},name{id}\n").into_bytes());
        }
    }
    let input = write_file(dir.path(), "late.csv", bytes);

    let err = fails_to_convert(&input);
    assert_not_utf8_tagged(&err, "UTF-8", "not-utf8-delimited");
    let fields = err.fields();
    assert_eq!(field(&fields, "line"), Some("11001"));
    assert_eq!(field(&fields, "byte"), Some("0xEB"));
}

#[test]
fn a_windows_1252_jsonl_bad_byte_names_its_line() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = b"{\"id\":1}\n{\"id\":2,\"name\":\"Zo".to_vec();
    bytes.push(0xEB);
    bytes.extend(b"\"}\n");
    let input = write_file(dir.path(), "cp.jsonl", bytes);

    let err = fails_to_convert(&input);
    assert_not_utf8(&err, "UTF-8");
    let fields = err.fields();
    assert_eq!(field(&fields, "line"), Some("2"));
    assert_eq!(field(&fields, "byte"), Some("0xEB"));
}

#[test]
fn a_windows_1252_csv_refusal_names_the_input_encoding_option() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "legacy.csv", b"name,city\nJos\xE9,M\xFCnchen\n");

    let err = fails_to_convert(&input);
    assert_not_utf8_tagged(&err, "UTF-8", "not-utf8-delimited");
    let fields = err.fields();
    assert_eq!(field(&fields, "line"), Some("2"));
    assert_eq!(field(&fields, "byte"), Some("0xE9"));
    assert!(
        err.to_string().ends_with(
            "(invalid byte 0xE9 on line 2) \u{2014} if its text is Western European, set the input \
             encoding to windows-1252, if it is Central European, windows-1250, or if it is \
             Turkish, windows-1254 (Text encoding in the desktop app, or --input-encoding on the \
             command line); otherwise re-save the file as UTF-8 and try again"
        ),
        "{err}"
    );
}

#[test]
fn a_refused_central_european_or_turkish_csv_names_the_page_that_reads_it() {
    for (bytes, page, line) in [
        (
            &b"Nov\xFD,Dvo\xF8\xE1k\n"[..],
            CodePage::Windows1250,
            "Nový,Dvořák",
        ),
        (
            b"ora\xBA,Constan\xFEa\n",
            CodePage::Windows1250,
            "oraş,Constanţa",
        ),
        (
            b"\xA3ucja,\xA3\xF3d\x9F\n",
            CodePage::Windows1250,
            "Łucja,Łódź",
        ),
        (
            b"I\xFE\xFDk,\xDDzmir\n",
            CodePage::Windows1254,
            "Işık,İzmir",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let input = write_file(dir.path(), "legacy.csv", [b"a,b\n", bytes].concat());
        let refusal = fails_to_convert(&input).to_string();
        let encoding = InputEncoding::CodePage(page);
        assert!(refusal.contains(encoding.tag()), "{page}: {refusal}");
        let output = dir.path().join("out.tsv");
        let options = ConvertOptions {
            to: OutputFormat::Tsv,
            csv: CsvOptions {
                encoding: Some(encoding),
                ..CsvOptions::default()
            },
            ..ConvertOptions::default()
        };
        convert(&input, &output, &options, |_| {}).unwrap();
        assert_eq!(
            std::fs::read_to_string(&output).unwrap(),
            format!("a\tb\n{}\n", line.replace(',', "\t"))
        );
    }
}
