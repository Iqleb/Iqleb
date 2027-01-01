use crate::common::options::options_for;
use crate::common::write_file;
use iqleb_core::{convert, inspect_with, CsvOptions, OutputFormat};

const SIGNATURES: [(&str, &[u8], &str); 8] = [
    (
        "a Parquet file",
        b"PAR1\x15\x04\x15\x80\x01\x15\x80\x01L\x15\x00\x00\x08\x00\x00\x00PAR1",
        "rename it to .parquet",
    ),
    (
        "an ORC file",
        b"ORC\n\x06\x12\x04\x08dP\x00\n\x14\n\x02\x00\x00\x08\x10\x00\x82\xf4\x03\x03ORC\x0a",
        "rename it to .orc",
    ),
    (
        "an Avro file",
        b"Obj\x01\x04\x16avro.schema\x80\x02{\"type\"",
        "rename it to .avro",
    ),
    (
        "an Arrow IPC file",
        b"ARROW1\x00\x00\xff\xff\xff\xff\x88\x00ARROW1",
        "rename it to .arrow",
    ),
    (
        "a SQLite database",
        b"SQLite format 3\x00\x10\x00\x01\x01\x00\x40\x20",
        "rename it to .db",
    ),
    (
        "a Stata data file",
        b"<stata_dta><header><release>118</release><byteorder>LSF</byteorder>",
        "rename it to .dta",
    ),
    (
        "a SAS transport file",
        b"HEADER RECORD*******LIBRARY HEADER RECORD!!!!!!!000000000000000000000000000000  ",
        "rename it to .xpt",
    ),
    (
        "a ZIP package such as an Excel or Word file",
        b"PK\x03\x04\x14\x00\x00\x00\x08\x00",
        "rename it to .xlsx, .ods or .docx",
    ),
];

const EXTENSIONS: [&str; 4] = ["csv", "tsv", "json", "jsonl"];

fn to_parquet(input: &std::path::Path) -> Result<(), iqleb_core::IqlebError> {
    let options = options_for(OutputFormat::Parquet);
    convert(
        input,
        &input.with_extension("out.parquet"),
        &options,
        |_| {},
    )
    .map(|_| ())
}

#[test]
fn binary_signatures_under_text_extensions_name_the_real_format() {
    let dir = tempfile::tempdir().unwrap();
    for (format, bytes, advice) in SIGNATURES {
        for ext in EXTENSIONS {
            let input = write_file(dir.path(), &format!("real_named.{ext}"), bytes);
            let message = to_parquet(&input).unwrap_err().to_string();
            assert!(
                message.contains(&format!("starts like {format}")),
                "{format} {ext}: {message}"
            );
            assert!(message.contains(advice), "{format} {ext}: {message}");
            assert!(
                !message.contains("Windows-1252"),
                "{format} {ext}: {message}"
            );
            let inspected = inspect_with(&input, None, &CsvOptions::default())
                .unwrap_err()
                .to_string();
            assert_eq!(inspected, message, "{format} {ext}");
        }
    }
}

#[test]
fn text_that_starts_with_signature_letters_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let texts: [&[u8]; 6] = [
        b"PAR1,b\n1,2\n",
        b"ORC,b\n1,2\n",
        b"Obj,b\n1,2\n",
        b"ARROW1,b\n1,2\n",
        b"SQLite format 3,b\n1,2\n",
        b"PK,b\n1,2\n",
    ];
    for (i, text) in texts.into_iter().enumerate() {
        let input = write_file(dir.path(), &format!("text{i}.csv"), text);
        to_parquet(&input).unwrap_or_else(|e| panic!("{}: {e}", String::from_utf8_lossy(text)));
    }
}

#[test]
fn other_encodings_keep_the_windows_1252_advice() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "latin.csv", b"a,b\n\xe9,2\n");
    let message = to_parquet(&input).unwrap_err().to_string();
    assert!(message.contains("windows-1252"), "{message}");
}

#[test]
fn text_with_a_control_byte_after_signature_letters_converts() {
    let dir = tempfile::tempdir().unwrap();
    let texts: [&[u8]; 4] = [
        b"PAR1,a\x1b[0m\n1,2\n",
        b"ORC\x0b,b\n1,2\n",
        b"PAR1,\x00b\n1,2\n",
        b"ORC\x0c,b\n1,ORC\x0b",
    ];
    for (i, text) in texts.into_iter().enumerate() {
        let input = write_file(dir.path(), &format!("control{i}.csv"), text);
        to_parquet(&input).unwrap_or_else(|e| panic!("{}: {e}", String::from_utf8_lossy(text)));
        inspect_with(&input, None, &CsvOptions::default()).unwrap();
    }
}

#[test]
fn a_real_parquet_file_under_a_text_name_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let source = write_file(dir.path(), "source.csv", b"PAR1,b\n1,2\n");
    let real = dir.path().join("real.parquet");
    let options = options_for(OutputFormat::Parquet);
    convert(&source, &real, &options, |_| {}).unwrap();
    let bytes = std::fs::read(&real).unwrap();
    for ext in EXTENSIONS {
        let input = write_file(dir.path(), &format!("renamed.{ext}"), &bytes);
        let message = to_parquet(&input).unwrap_err().to_string();
        assert!(
            message.contains("starts like a Parquet file"),
            "{ext}: {message}"
        );
    }
}

#[test]
fn a_text_file_with_a_nul_tail_after_signature_letters_does_not_panic() {
    let dir = tempfile::tempdir().unwrap();
    let mut long_tail = b"ORC\x0b,b\n1,2\n".to_vec();
    long_tail.extend([0u8; 256]);
    let texts: [&[u8]; 3] = [b"ORC\x0b,b\n1,2\n\x00", b"\x00", &long_tail];
    for (i, text) in texts.into_iter().enumerate() {
        let input = write_file(dir.path(), &format!("nul{i}.csv"), text);
        let outcome = std::panic::catch_unwind(|| to_parquet(&input));
        assert!(outcome.is_ok(), "{i}: panicked");
        if let Ok(Err(e)) = outcome {
            assert!(!e.to_string().contains("starts like"), "{i}: {e}");
        }
    }
}
