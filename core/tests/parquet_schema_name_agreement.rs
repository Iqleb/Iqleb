use crate::common;
use crate::common::options::options_for;
use crate::common::parquet_footer::footer_range;

use arrow::array::{ArrayRef, Int64Array, ListArray, RecordBatch, StringArray};
use arrow::datatypes::Int32Type;
use iqleb_core::OutputFormat;
use parquet::arrow::arrow_writer::ArrowWriterOptions;
use parquet::arrow::ArrowWriter;
use parquet::basic::Compression;
use parquet::file::properties::WriterProperties;
use std::path::Path;
use std::sync::Arc;

fn without_arrow_schema(compression: Compression) -> Vec<u8> {
    in_row_groups(compression, 1 << 20)
}

fn in_row_groups(compression: Compression, group_size: usize) -> Vec<u8> {
    let items = ListArray::from_iter_primitive::<Int32Type, _, _>(
        (0..20).map(|i| Some((0..i % 3).map(Some).collect::<Vec<_>>())),
    );
    let batch = RecordBatch::try_from_iter(vec![
        (
            "alpha",
            Arc::new(Int64Array::from_iter_values(0..20)) as ArrayRef,
        ),
        (
            "bravo",
            Arc::new(StringArray::from_iter_values(
                (0..20).map(|i| format!("s{i}")),
            )),
        ),
        ("items", Arc::new(items)),
    ])
    .unwrap();
    let properties = WriterProperties::builder()
        .set_compression(compression)
        .set_max_row_group_row_count(Some(group_size))
        .build();
    let options = ArrowWriterOptions::new()
        .with_properties(properties)
        .with_skip_arrow_metadata(true);
    let mut bytes = Vec::new();
    let mut writer =
        ArrowWriter::try_new_with_options(&mut bytes, batch.schema(), options).unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    bytes
}

fn renamed(bytes: &[u8], name: &str, occurrence: usize) -> Vec<u8> {
    let footer = footer_range(bytes).start;
    let at = footer + position(&bytes[footer..], name.as_bytes(), occurrence);
    let mut out = bytes.to_vec();
    out[at + name.len() - 1] += 1;
    out
}

fn convert(path: &Path) -> Result<(), iqleb_core::IqlebError> {
    let options = options_for(OutputFormat::Csv);
    iqleb_core::convert(path, &path.with_extension("csv"), &options, |_| {}).map(|_| ())
}

#[test]
fn a_file_without_an_embedded_arrow_schema_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    for compression in [Compression::UNCOMPRESSED, Compression::SNAPPY] {
        let path = common::write_file(dir.path(), "ok.parquet", without_arrow_schema(compression));
        convert(&path).unwrap();
        iqleb_core::inspect(&path, None).unwrap();
    }
}

#[test]
fn a_renamed_schema_element_or_chunk_path_is_refused_as_a_damaged_footer() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = without_arrow_schema(Compression::SNAPPY);
    for name in ["alpha", "bravo", "items", "list", "item"] {
        for occurrence in 0..2 {
            let path =
                common::write_file(dir.path(), "bad.parquet", renamed(&bytes, name, occurrence));
            let error = convert(&path).unwrap_err();
            assert_eq!(error.kind(), "invalid-data", "{name} {occurrence}");
            assert!(
                error
                    .to_string()
                    .ends_with("expected Parquet: the footer is damaged"),
                "{name} {occurrence}: {error}"
            );
            let inspected = iqleb_core::inspect(&path, None).unwrap_err();
            assert_eq!(
                inspected.to_string(),
                error.to_string(),
                "{name} {occurrence}"
            );
        }
    }
}

fn with_footer(bytes: &[u8], edit: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
    let footer = footer_range(bytes);
    let mut metadata = bytes[footer.clone()].to_vec();
    edit(&mut metadata);
    let mut out = bytes[..footer.start].to_vec();
    out.extend_from_slice(&metadata);
    out.extend_from_slice(&(metadata.len() as u32).to_le_bytes());
    out.extend_from_slice(b"PAR1");
    out
}

fn position(haystack: &[u8], needle: &[u8], occurrence: usize) -> usize {
    haystack
        .windows(needle.len())
        .enumerate()
        .filter(|(_, window)| *window == needle)
        .nth(occurrence)
        .map(|(offset, _)| offset)
        .unwrap()
}

fn assert_footer_damaged(bytes: &[u8]) {
    let dir = tempfile::tempdir().unwrap();
    let path = common::write_file(dir.path(), "bad.parquet", bytes);
    let error = convert(&path).unwrap_err();
    assert_eq!(error.kind(), "invalid-data", "{error}");
    assert!(
        error
            .to_string()
            .ends_with("expected Parquet: the footer is damaged"),
        "{error}"
    );
}

#[test]
fn a_chunk_path_longer_or_shorter_than_its_schema_path_is_refused() {
    let bytes = without_arrow_schema(Compression::SNAPPY);
    let longer = with_footer(&bytes, |metadata| {
        let at = position(metadata, b"\x18\x05alpha", 1);
        metadata[at] = 0x28;
        metadata.splice(at + 7..at + 7, [0x01, b'x']);
    });
    assert_footer_damaged(&longer);
    for kept in [2usize, 1, 0] {
        let shorter = with_footer(&bytes, |metadata| {
            let at = position(metadata, b"\x38\x05items\x04list\x04item", 0);
            let parts: [&[u8]; 3] = [b"\x05items", b"\x04list", b"\x04item"];
            metadata[at] = ((kept as u8) << 4) | 0x08;
            let from = at + 1 + parts[..kept].iter().map(|part| part.len()).sum::<usize>();
            metadata.drain(from..at + 1 + parts.iter().map(|part| part.len()).sum::<usize>());
        });
        assert_footer_damaged(&shorter);
    }
}

#[test]
fn a_chunk_without_a_path_in_schema_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = without_arrow_schema(Compression::SNAPPY);
    let reference = common::write_file(dir.path(), "ref.parquet", &bytes);
    convert(&reference).unwrap();
    let stripped = with_footer(&bytes, |metadata| {
        let at = position(metadata, b"\x19\x18\x05alpha", 0);
        metadata.drain(at..at + 8);
        assert_eq!(metadata[at], 0x15);
        metadata[at] = 0x25;
    });
    let path = common::write_file(dir.path(), "stripped.parquet", &stripped);
    convert(&path).unwrap();
    assert_eq!(
        std::fs::read(path.with_extension("csv")).unwrap(),
        std::fs::read(reference.with_extension("csv")).unwrap()
    );
}

#[test]
fn a_renamed_name_in_any_row_group_is_refused_as_a_damaged_footer() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = in_row_groups(Compression::SNAPPY, 5);
    let reference = common::write_file(dir.path(), "ref.parquet", &bytes);
    convert(&reference).unwrap();
    let occurrences = bytes[footer_range(&bytes)]
        .windows(b"alpha".len())
        .filter(|window| *window == b"alpha")
        .count();
    assert_eq!(occurrences, 1 + 4);
    for name in ["alpha", "bravo", "items"] {
        for occurrence in 0..occurrences {
            let path =
                common::write_file(dir.path(), "bad.parquet", renamed(&bytes, name, occurrence));
            let error = convert(&path).unwrap_err();
            assert_eq!(error.kind(), "invalid-data", "{name} {occurrence}");
            assert!(
                error
                    .to_string()
                    .ends_with("expected Parquet: the footer is damaged"),
                "{name} {occurrence}: {error}"
            );
        }
    }
}

fn with_part(bytes: &[u8], name: &str, occurrence: usize, replacement: &[u8]) -> Vec<u8> {
    let needle = [&[name.len() as u8][..], name.as_bytes()].concat();
    with_footer(bytes, |metadata| {
        let at = position(metadata, &needle, occurrence);
        metadata.splice(
            at..at + needle.len(),
            [&[replacement.len() as u8][..], replacement].concat(),
        );
    })
}

#[test]
fn a_path_part_equal_to_its_schema_name_converts_and_any_other_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = without_arrow_schema(Compression::SNAPPY);
    for occurrence in 0..2 {
        let same = with_part(&bytes, "alpha", occurrence, b"alpha");
        convert(&common::write_file(dir.path(), "same.parquet", &same)).unwrap();
        for replacement in [
            &b"ALPHA"[..],
            b"Alpha",
            b"alphA",
            b"alpha\0",
            b"alphab",
            b"alpha_",
            b"alph",
            b"lpha",
            b"a",
            b"",
        ] {
            assert_footer_damaged(&with_part(&bytes, "alpha", occurrence, replacement));
        }
    }
}
