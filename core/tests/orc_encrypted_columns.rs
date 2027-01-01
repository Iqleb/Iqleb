use crate::common::options::options_for;
use crate::orc_support_files::{copy_to, fixture_path, orc_of, rewrite_footer};
use arrow::array::{ArrayRef, Int64Array, RecordBatch};
use iqleb_core::{convert, IqlebError, OutputFormat};
use orc_rust::proto;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn convert_jsonl(input: &Path) -> Result<PathBuf, IqlebError> {
    let output = input.with_extension("jsonl");
    let options = options_for(OutputFormat::Jsonl);
    convert(input, &output, &options, |_| {})?;
    Ok(output)
}

fn write_orc(path: &Path, columns: usize) {
    let values: ArrayRef = Arc::new(Int64Array::from(vec![1, 2]));
    let batch = RecordBatch::try_from_iter((0..columns).map(|i| (format!("c{i}"), values.clone())))
        .unwrap();
    std::fs::write(path, orc_of(&batch)).expect("write ORC fixture");
}

fn with_encryption(path: &Path, roots: &[u32]) {
    let bytes = std::fs::read(path).expect("read ORC fixture");
    let encrypted = rewrite_footer(&bytes, |footer| {
        footer.encryption = Some(proto::Encryption {
            variants: roots
                .iter()
                .map(|&root| proto::EncryptionVariant {
                    root: Some(root),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        });
    });
    std::fs::write(path, encrypted).expect("write ORC fixture");
}

fn assert_refused_as_encrypted(error: &IqlebError, columns: &str) {
    let text = error.to_string();
    assert_eq!(error.kind(), "document-refused", "{text}");
    assert!(text.contains("(encrypted at orc-footer)"), "{text}");
    assert!(text.contains(columns), "{text}");
}

#[test]
fn the_apache_orc_encrypted_samples_are_refused_naming_their_columns() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["sample1.orc", "sample2.orc"] {
        let sample = copy_to(dir.path(), &fixture_path("orc-encrypted", name));
        let error = convert_jsonl(&sample).unwrap_err();
        assert_refused_as_encrypted(&error, "'ssn', 'email'");
        assert!(!sample.with_extension("jsonl").exists());
        let error = iqleb_core::inspect(&sample, None).unwrap_err();
        assert_refused_as_encrypted(&error, "'ssn', 'email'");
    }
}

#[test]
fn only_the_encrypted_columns_are_named_and_a_long_list_is_cut() {
    let dir = tempfile::tempdir().unwrap();
    let some = dir.path().join("some.orc");
    write_orc(&some, 3);
    with_encryption(&some, &[3]);
    let error = convert_jsonl(&some).unwrap_err();
    assert_refused_as_encrypted(&error, "the columns 'c2';");

    let five = dir.path().join("five.orc");
    write_orc(&five, 6);
    with_encryption(&five, &[1, 2, 3, 4, 5]);
    let error = convert_jsonl(&five).unwrap_err();
    assert_refused_as_encrypted(&error, "'c0', 'c1', 'c2', 'c3', 'c4';");

    let many = dir.path().join("many.orc");
    write_orc(&many, 8);
    with_encryption(&many, &[1, 2, 3, 4, 5, 6, 7]);
    let error = convert_jsonl(&many).unwrap_err();
    assert_refused_as_encrypted(&error, "'c0', 'c1', 'c2', 'c3', 'c4', and 2 more;");
}

#[test]
fn an_encryption_section_without_variants_is_not_encryption() {
    let dir = tempfile::tempdir().unwrap();
    let plain = dir.path().join("plain.orc");
    write_orc(&plain, 2);
    with_encryption(&plain, &[]);
    let output = convert_jsonl(&plain).expect("no encrypted column, so nothing to refuse");
    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        "{\"c0\":1,\"c1\":1}\n{\"c0\":2,\"c1\":2}\n"
    );
}

#[test]
fn a_variant_that_names_no_column_is_still_refused_and_never_misattributed() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("odd.orc");
    for (roots, named) in [
        (vec![0], "encrypts some of its columns;"),
        (vec![4], "encrypts some of its columns;"),
        (vec![99], "encrypts some of its columns;"),
        (vec![1, 99], "the columns 'c0';"),
    ] {
        write_orc(&file, 3);
        with_encryption(&file, &roots);
        let error = convert_jsonl(&file).unwrap_err();
        assert_refused_as_encrypted(&error, named);
    }
}
