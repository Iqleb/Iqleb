use crate::common::error_fields::field_in as field;
use crate::common::utf16::utf16;
use crate::common::write_file;
use iqleb_core::{
    convert, inspect_with, ConvertOptions, CsvOptions, InputEncoding, IqlebError, OutputFormat,
};
use std::path::Path;

fn declared(encoding: InputEncoding) -> CsvOptions {
    CsvOptions {
        encoding: Some(encoding),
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

fn assert_refused(input: &Path, encoding: InputEncoding, name: &str) {
    let err = to_tsv(input, declared(encoding)).unwrap_err();
    assert_eq!(err.kind(), "invalid-data", "{name}: {err}");
    assert!(
        err.to_string().contains(&encoding.to_string()),
        "{name}: {err}"
    );
    let err = inspect_with(input, None, &declared(encoding)).unwrap_err();
    assert_eq!(err.kind(), "invalid-data", "{name}: {err}");
}

#[test]
fn utf16_declared_on_ascii_text_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let ascii = write_file(dir.path(), "ascii.csv", b"name,city\nAnn,Oslo\nBob,Rome\n");
    let tsv = write_file(
        dir.path(),
        "tabs.csv",
        b"name\tcity\nAnn\tOslo\nBob\tRome\nCy\tBern\n".repeat(8),
    );
    let cp1252 = write_file(dir.path(), "cp.csv", b"a,b\n1,\xE9\n2,y\n");
    for encoding in [InputEncoding::Utf16Le, InputEncoding::Utf16Be] {
        assert_refused(&ascii, encoding, "ascii");
        assert_refused(&tsv, encoding, "tsv");
        assert_refused(&cp1252, encoding, "cp1252");
    }
}

#[test]
fn utf16_declared_on_ascii_text_with_a_stray_nul_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = b"name,city\nAnn,Oslo\nBob,Rome\nCy,Bern\nDi,Linz\nEd,Graz\n".repeat(4);
    bytes.push(0);
    bytes.push(b'\n');
    let input = write_file(dir.path(), "stray.csv", bytes);

    assert_refused(&input, InputEncoding::Utf16Le, "stray");
}

#[test]
fn utf8_and_windows_1252_declared_on_nul_interleaved_text_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let text = "a,b\n1,x\n2,y\n";
    for (name, le) in [("le", true), ("be", false)] {
        let input = write_file(dir.path(), &format!("{name}.csv"), utf16(text, false, le));
        for encoding in [InputEncoding::Utf8, InputEncoding::Windows1252] {
            let err = to_tsv(&input, declared(encoding)).unwrap_err();
            assert_eq!(err.kind(), "invalid-data", "{name}: {err}");
            assert!(
                err.to_string().contains("--input-encoding utf-16"),
                "{name}: {err}"
            );
        }
    }
}

#[test]
fn genuine_utf16_still_converts_when_declared() {
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        ("ascii", "a,b\n1,2\n"),
        ("cjk", "名前,都市\n太郎,東京\n"),
        ("emoji", "a,b\n😀,𝄞\n"),
        ("header_only", "a,b\n"),
        ("cjk_single_cell", "日本語の見出し"),
        ("cjk_name_cell", "名前"),
        ("devanagari", "नमस्ते"),
        ("devanagari_tab_table", "नाम\tशहर\nराम\tदिल्ली\n"),
        ("devanagari_comma_table", "नाम,शहर\nराम,दिल्ली\n"),
        ("devanagari_column", "राम\nसीता\n"),
        ("bengali", "ঢাকা"),
        ("gurmukhi", "ਪੰਜਾਬੀ"),
        ("gujarati", "ગુજરાતી"),
        ("oriya", "ଓଡ଼ିଆ"),
        ("tamil", "தமிழ்"),
        ("telugu", "తెలుగు"),
        ("kannada", "ಕನ್ನಡ"),
        ("malayalam", "മലയാളം"),
        ("sinhala", "සිංහල"),
        ("cyrillic", "Привет"),
        ("greek", "Γειά σου"),
        ("hebrew", "שלום"),
        ("arabic", "مرحبا"),
        ("thai", "สวัสดี"),
        ("latin_extended", "ŁódźŻółć"),
        ("cyrillic_newline", "Привет\n"),
    ];
    for (name, text) in cases {
        for (encoding, le) in [
            (InputEncoding::Utf16Le, true),
            (InputEncoding::Utf16Be, false),
        ] {
            for bom in [false, true] {
                let input = write_file(
                    dir.path(),
                    &format!("{name}_{le}_{bom}.csv"),
                    utf16(text, bom, le),
                );
                to_tsv(&input, declared(encoding))
                    .unwrap_or_else(|e| panic!("{name} le={le} bom={bom}: {e}"));
                inspect_with(&input, None, &declared(encoding))
                    .unwrap_or_else(|e| panic!("inspect {name} le={le} bom={bom}: {e}"));
            }
        }
    }
}

#[test]
fn the_refusal_names_the_declared_encoding_line_offset_and_first_byte() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "ab.csv", b"a,b\n1,2\n");

    let err = to_tsv(&input, declared(InputEncoding::Utf16Be)).unwrap_err();

    let fields = err.fields();
    assert_eq!(field(&fields, "detailTag"), Some("invalid-encoded-text"));
    assert_eq!(field(&fields, "encoding"), Some("UTF-16BE"));
    assert_eq!(field(&fields, "line"), Some("1"));
    assert_eq!(field(&fields, "offset"), Some("0"));
    assert_eq!(field(&fields, "byte"), Some("0x61"));
}

#[test]
fn a_large_ascii_file_declared_utf16_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("id,name\n");
    for id in 0..200_000 {
        text.push_str(&format!("{id},name{id}\n"));
    }
    let input = write_file(dir.path(), "large.csv", text.into_bytes());

    let err = to_tsv(&input, declared(InputEncoding::Utf16Le)).unwrap_err();

    assert_eq!(err.kind(), "invalid-data", "{err}");
}

#[test]
fn a_marked_utf16_file_of_ascii_range_units_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let text = "慮敭Ⱜ".repeat(100);
    let input = write_file(dir.path(), "marked.csv", utf16(&text, true, true));

    to_tsv(&input, declared(InputEncoding::Utf16Le)).unwrap();
}
