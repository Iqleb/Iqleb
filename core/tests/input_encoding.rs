use crate::common::error_fields::field_in as field;
use crate::common::utf16::utf16;
use crate::common::write_file;
use iqleb_core::{
    convert, inspect_with, ConvertOptions, CsvOptions, InputEncoding, IqlebError, OutputFormat,
};
use std::io::Write;
use std::path::Path;

const TABLE: &str = "id;name;note\n1;Zoë Müller;“quoted”, – dash\n2;José;€5 ™\n";

fn windows_1252(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| match c {
            '€' => 0x80,
            '“' => 0x93,
            '”' => 0x94,
            '–' => 0x96,
            '™' => 0x99,
            c if (c as u32) < 0x100 => c as u8,
            other => panic!("{other} is not Windows-1252"),
        })
        .collect()
}

fn with_encoding(encoding: Option<InputEncoding>) -> CsvOptions {
    CsvOptions {
        encoding,
        delimiter: Some(b';'),
        ..CsvOptions::default()
    }
}

fn to_tsv(input: &Path, csv: CsvOptions) -> Result<String, IqlebError> {
    let output = input.with_extension("out.tsv");
    let options = ConvertOptions {
        to: OutputFormat::Tsv,
        csv,
        ..ConvertOptions::default()
    };
    convert(input, &output, &options, |_| {})?;
    Ok(std::fs::read_to_string(output).unwrap())
}

fn expected() -> String {
    TABLE.replace(';', "	")
}

#[test]
fn utf16_byte_order_marks_decode_without_a_declaration() {
    let dir = tempfile::tempdir().unwrap();
    for (name, le) in [("le.csv", true), ("be.csv", false)] {
        let input = write_file(dir.path(), name, utf16(TABLE, true, le));
        let csv = CsvOptions {
            delimiter: Some(b';'),
            ..CsvOptions::default()
        };
        assert_eq!(to_tsv(&input, csv).unwrap(), expected(), "{name}");
    }
}

#[test]
fn declared_encodings_decode_exact_text() {
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        (
            "le_marked.csv",
            utf16(TABLE, true, true),
            InputEncoding::Utf16Le,
        ),
        (
            "le_bare.csv",
            utf16(TABLE, false, true),
            InputEncoding::Utf16Le,
        ),
        (
            "be_bare.csv",
            utf16(TABLE, false, false),
            InputEncoding::Utf16Be,
        ),
        (
            "be_marked.csv",
            utf16(TABLE, true, false),
            InputEncoding::Utf16Be,
        ),
        (
            "cp1252.csv",
            windows_1252(TABLE),
            InputEncoding::Windows1252,
        ),
        (
            "utf8_marked.csv",
            [&[0xEF, 0xBB, 0xBF][..], TABLE.as_bytes()].concat(),
            InputEncoding::Utf8,
        ),
        ("utf8.csv", TABLE.as_bytes().to_vec(), InputEncoding::Utf8),
    ];
    for (name, bytes, encoding) in cases {
        let input = write_file(dir.path(), name, bytes);
        assert_eq!(
            to_tsv(&input, with_encoding(Some(encoding))).unwrap(),
            expected(),
            "{name}"
        );
    }
}

#[test]
fn a_utf16_txt_file_is_sniffed_from_decoded_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "unicode_text.txt",
        utf16("name\tcity\nZoë\tMünchen\nJosé\tSão Paulo\n", true, true),
    );

    let inspected = inspect_with(&input, None, &CsvOptions::default()).unwrap();

    let names: Vec<_> = inspected.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["name", "city"]);
    assert!(!inspected.looks_non_tabular);
    assert_eq!(inspected.sample[1][1].as_deref(), Some("São Paulo"));
    assert_eq!(
        to_tsv(&input, CsvOptions::default()).unwrap(),
        "name	city
Zoë	München
José	São Paulo
"
    );
}

#[test]
fn a_windows_1252_preview_shows_decoded_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "legacy.csv", windows_1252(TABLE));

    let inspected = inspect_with(
        &input,
        None,
        &with_encoding(Some(InputEncoding::Windows1252)),
    )
    .unwrap();

    assert_eq!(inspected.sample[0][1].as_deref(), Some("Zoë Müller"));
    assert_eq!(inspected.sample[0][2].as_deref(), Some("“quoted”, – dash"));
}

#[test]
fn a_sep_directive_in_a_utf16_file_still_sets_the_delimiter() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "excel.csv",
        utf16("sep=;\nid;name\n1;Zoë\n", true, true),
    );

    assert_eq!(
        to_tsv(&input, CsvOptions::default()).unwrap(),
        "id	name
1	Zoë
"
    );
}

#[test]
fn a_lone_cr_sep_directive_in_a_utf16_file_sets_the_delimiter() {
    let dir = tempfile::tempdir().unwrap();
    for (name, le) in [("le.csv", true), ("be.csv", false)] {
        let input = write_file(dir.path(), name, utf16("sep=;\rid;name\r1;Zoë\r", true, le));
        assert_eq!(
            to_tsv(&input, CsvOptions::default()).unwrap(),
            "id	name
1	Zoë
",
            "{name}"
        );
    }
}

#[test]
fn text_first_and_declared_types_read_the_same_decoded_fields() {
    let dir = tempfile::tempdir().unwrap();
    let body = "code;amount\n007;1,5\n010;2\n";
    let input = write_file(dir.path(), "codes.csv", utf16(body, true, true));
    let text_first = CsvOptions {
        all_strings: true,
        ..with_encoding(None)
    };
    let all_text = to_tsv(&input, text_first).unwrap();
    assert_eq!(
        all_text,
        "code	amount
007	1,5
010	2
"
    );

    let utf8 = write_file(dir.path(), "codes_utf8.csv", body);
    let text_first_utf8 = CsvOptions {
        all_strings: true,
        ..with_encoding(None)
    };
    assert_eq!(to_tsv(&utf8, text_first_utf8).unwrap(), all_text);
    assert_eq!(
        to_tsv(&input, with_encoding(None)).unwrap(),
        to_tsv(&utf8, with_encoding(None)).unwrap()
    );
}

#[test]
fn compressed_inputs_are_decoded_after_decompression() {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes, encoding) in [
        ("le.csv.gz", utf16(TABLE, true, true), None),
        (
            "cp.csv.gz",
            windows_1252(TABLE),
            Some(InputEncoding::Windows1252),
        ),
    ] {
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(&bytes).unwrap();
        let input = write_file(dir.path(), name, gz.finish().unwrap());
        assert_eq!(
            to_tsv(&input, with_encoding(encoding)).unwrap(),
            expected(),
            "{name}"
        );
    }
}

#[test]
fn a_large_utf16_file_converts_every_row_without_the_byte_range_scan() {
    let dir = tempfile::tempdir().unwrap();
    let mut body = String::from("id,name\n");
    let mut expected = String::from("id\tname\n");
    let mut rows = 0;
    while body.len() < 5 * 1024 * 1024 {
        rows += 1;
        body.push_str(&format!("{rows},Zoë {rows}\n"));
        expected.push_str(&format!("{rows}\tZoë {rows}\n"));
    }
    let input = write_file(dir.path(), "large.csv", utf16(&body, true, true));
    assert!(std::fs::metadata(&input).unwrap().len() > 8 * 1024 * 1024);

    let output = to_tsv(&input, CsvOptions::default()).unwrap();

    assert_eq!(output, expected);
}

#[test]
fn an_undefined_windows_1252_byte_is_refused_with_its_context() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = windows_1252("id;name\n1;Zoë\n2;Jos");
    bytes.extend([0x81, b'\n']);
    let input = write_file(dir.path(), "undefined.csv", bytes);

    let err = to_tsv(&input, with_encoding(Some(InputEncoding::Windows1252))).unwrap_err();

    assert_eq!(err.kind(), "invalid-data", "{err}");
    let fields = err.fields();
    assert_eq!(field(&fields, "detailTag"), Some("invalid-encoded-text"));
    assert_eq!(field(&fields, "encoding"), Some("Windows-1252"));
    assert_eq!(field(&fields, "line"), Some("3"));
    assert_eq!(field(&fields, "offset"), Some("19"));
    assert_eq!(field(&fields, "byte"), Some("0x81"));
}

#[test]
fn a_malformed_utf16_sequence_after_the_sample_names_its_line_and_offset() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("id,name\n");
    for id in 1..=11_000 {
        text.push_str(&format!("{id},n{id}\n"));
    }
    let mut bytes = utf16(&text, true, true);
    let offset = bytes.len() as u64;
    bytes.extend(utf16("11001,x", false, true));
    bytes.extend(0xD800u16.to_le_bytes());
    bytes.extend(utf16("\n", false, true));
    let input = write_file(dir.path(), "late.csv", bytes);

    let err = to_tsv(&input, CsvOptions::default()).unwrap_err();

    let fields = err.fields();
    assert_eq!(
        field(&fields, "detailTag"),
        Some("invalid-encoded-text"),
        "{err}"
    );
    assert_eq!(field(&fields, "encoding"), Some("UTF-16LE"));
    assert_eq!(field(&fields, "line"), Some("11002"));
    assert_eq!(
        field(&fields, "offset"),
        Some((offset + 14).to_string().as_str())
    );
    assert!(err.to_string().contains("line 11002"), "{err}");
}

#[test]
fn an_odd_trailing_byte_in_a_utf16_file_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = utf16("a,b\n1,2\n", true, true);
    bytes.push(b'3');
    let input = write_file(dir.path(), "odd.csv", bytes);

    let err = to_tsv(&input, CsvOptions::default()).unwrap_err();

    let fields = err.fields();
    assert_eq!(
        field(&fields, "detailTag"),
        Some("invalid-encoded-text"),
        "{err}"
    );
    assert_eq!(field(&fields, "byte"), Some("0x33"));
}

#[test]
fn a_byte_order_mark_that_contradicts_the_declared_encoding_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        (
            "utf16_vs_utf8.csv",
            utf16(TABLE, true, true),
            InputEncoding::Utf8,
            "UTF-16LE",
            "UTF-8",
        ),
        (
            "be_vs_le.csv",
            utf16(TABLE, true, false),
            InputEncoding::Utf16Le,
            "UTF-16BE",
            "UTF-16LE",
        ),
        (
            "utf8_vs_1252.csv",
            [&[0xEF, 0xBB, 0xBF][..], TABLE.as_bytes()].concat(),
            InputEncoding::Windows1252,
            "UTF-8",
            "Windows-1252",
        ),
    ];
    for (name, bytes, declared, found, declared_name) in cases {
        let input = write_file(dir.path(), name, bytes);
        let err = to_tsv(&input, with_encoding(Some(declared))).unwrap_err();
        let fields = err.fields();
        assert_eq!(
            field(&fields, "detailTag"),
            Some("encoding-conflict"),
            "{err}"
        );
        assert_eq!(field(&fields, "found"), Some(found), "{name}");
        assert_eq!(field(&fields, "declared"), Some(declared_name), "{name}");
    }
}

#[test]
fn undeclared_windows_1252_is_still_refused_as_not_utf8_delimited() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "legacy.csv", windows_1252(TABLE));

    let err = to_tsv(&input, with_encoding(None)).unwrap_err();

    assert_eq!(
        field(&err.fields(), "detailTag"),
        Some("not-utf8-delimited"),
        "{err}"
    );
}

#[test]
fn encoding_tokens_parse_without_guessing_latin_1() {
    for token in InputEncoding::TOKENS {
        assert_eq!(InputEncoding::parse(token).unwrap().tag(), token);
    }
    assert_eq!(
        InputEncoding::parse("UTF-16LE"),
        Some(InputEncoding::Utf16Le)
    );
    assert_eq!(InputEncoding::parse("latin-1"), None);
    assert_eq!(InputEncoding::parse("iso-8859-1"), None);
}

fn bomless_cases() -> Vec<(String, Vec<u8>, &'static str)> {
    let mut large = String::from("v\n");
    for i in 0..5_000 {
        large.push_str(&format!("row{i}\n"));
    }
    let texts = [
        ("one_header", "name\nalice\nbob\n".to_string()),
        ("one_crlf", "name\r\nalice\r\nbob\r\n".to_string()),
        ("one_bare", "alice\nbob\ncarol\n".to_string()),
        ("two_columns", "a,b\r\n1,2\r\n3,4\r\n".to_string()),
        ("tab_delimited", "a\tb\n1\t2\n".to_string()),
        ("short", "x\n1\n".to_string()),
        ("accented", "name\nZoë\nJosé\n".to_string()),
        ("large", large),
    ];
    let mut cases = Vec::new();
    for (name, text) in texts {
        cases.push((format!("{name}_le"), utf16(&text, false, true), "utf-16le"));
        cases.push((format!("{name}_be"), utf16(&text, false, false), "utf-16be"));
    }
    cases
}

#[test]
fn bomless_utf16_without_a_declaration_is_refused_naming_the_input_encoding() {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes, token) in bomless_cases() {
        let input = write_file(dir.path(), &format!("{name}.csv"), bytes);

        let err = to_tsv(&input, CsvOptions::default()).unwrap_err();

        let fields = err.fields();
        assert_eq!(
            field(&fields, "detailTag"),
            Some("not-utf8"),
            "{name}: {err}"
        );
        assert_eq!(field(&fields, "encoding"), Some(token), "{name}");
        assert!(
            err.to_string()
                .contains(&format!("--input-encoding {token}")),
            "{name}: {err}"
        );
        assert!(
            inspect_with(&input, None, &CsvOptions::default()).is_err(),
            "{name}"
        );
    }
}

#[test]
fn bomless_utf16_with_a_declaration_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes, token) in bomless_cases() {
        let input = write_file(dir.path(), &format!("{name}.csv"), bytes);
        let encoding = InputEncoding::parse(token).unwrap();
        let csv = CsvOptions {
            encoding: Some(encoding),
            ..CsvOptions::default()
        };

        let out = to_tsv(&input, csv).unwrap();

        assert!(!out.contains('\0'), "{name}");
    }
}

#[test]
fn a_utf8_file_with_a_stray_nul_in_a_cell_is_not_taken_for_utf16() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "stray.csv", b"id,note\n1,a\x00b\n2,plain\n");

    let out = to_tsv(&input, CsvOptions::default()).unwrap();

    assert_eq!(out, "id\tnote\n1\ta\0b\n2\tplain\n");
}
