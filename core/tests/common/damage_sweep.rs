use super::cut_file::assert_cut_is_seen;
use super::error_fields::field_in as field;
use super::parallel;
use iqleb_core::{convert, inspect, ConvertOptions, IqlebError, OutputFormat};
use std::path::Path;

const LIBRARY_TEXT: [&str; 18] = [
    "control character",
    "expected value",
    "expected `",
    "expected ident",
    "key must be a string",
    "trailing characters",
    "EOF while parsing",
    "invalid escape",
    "invalid number",
    "invalid type",
    "invalid unicode code point",
    "lone leading surrogate",
    "lone trailing surrogate",
    "unexpected end of hex escape",
    "number out of range",
    "recursion limit",
    "Json error",
    "is malformed:",
];

fn refusals(dir: &Path, name: &str, bytes: &[u8], to: OutputFormat) -> [Option<IqlebError>; 2] {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    let converted = convert(&path, &dir.join("out.bin"), &options, |_| {});
    let inspected = inspect(&path, None);
    [converted.err(), inspected.err()]
}

fn assert_iqleb_sentence(error: &IqlebError, what: &str, check_tag: bool) {
    let text = error.to_string();
    for library in LIBRARY_TEXT {
        assert!(!text.contains(library), "{what}: {text}");
    }
    assert!(
        !check_tag || field(&error.fields(), "detailTag") != Some("foreign"),
        "{what}: {text}"
    );
}

pub fn sweep_flips_and_cuts(
    test: &str,
    name: &str,
    valid: &[u8],
    to: OutputFormat,
    check_tag: bool,
) {
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let seeded: Vec<u8> = valid.iter().map(|_| (next() & 0xFF) as u8).collect();
    let swept = parallel::in_processes(test, 0..valid.len() * 2, |steps| {
        let dir = tempfile::tempdir().unwrap();
        let mut swept = 0;
        for step in steps {
            swept += 1;
            if let Some(length) = step.checked_sub(valid.len()) {
                let errors = refusals(dir.path(), name, &valid[..length], to);
                let extension = name.rsplit_once('.').unwrap().1;
                for error in &errors {
                    assert_cut_is_seen(extension, valid, length, error.is_some());
                }
                for error in errors.into_iter().flatten() {
                    assert_iqleb_sentence(&error, &format!("{name} cut at {length}"), check_tag);
                }
                continue;
            }
            for value in [
                0x00,
                0x7F,
                0xFF,
                seeded[step],
                b'"',
                b'\\',
                b'{',
                b'[',
                b':',
                b',',
            ] {
                let mut bytes = valid.to_vec();
                bytes[step] = value;
                for error in refusals(dir.path(), name, &bytes, to).into_iter().flatten() {
                    assert_iqleb_sentence(
                        &error,
                        &format!("{name} byte {step} set to {value}"),
                        check_tag,
                    );
                }
            }
        }
        swept
    });
    assert!(swept.is_none_or(|swept| swept == valid.len() * 2));
}
