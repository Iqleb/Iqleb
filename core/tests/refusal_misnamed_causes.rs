use crate::common::error_fields::tag_text as tag;
use crate::common::options::options_for;
use crate::common::write_file;
#[cfg(target_os = "linux")]
use crate::excel_legacy_allocation::{container, dimensions, number, workbook_stream};
use arrow::array::{ArrayRef, Int64Array, RecordBatch};
use iqleb_core::{convert, IqlebError, OutputFormat};
use orc_rust::ArrowWriterBuilder;
use std::path::Path;
use std::sync::Arc;

const STRUCT_KIND: u8 = 12;
const BIGINT_KIND: u8 = 4;

fn refusal(path: &Path) -> IqlebError {
    let options = options_for(OutputFormat::Csv);
    convert(path, &path.with_extension("csv"), &options, |_| {}).expect_err("must be refused")
}

fn orc_with_root_kind(kind: u8) -> Vec<u8> {
    let batch =
        RecordBatch::try_from_iter([("a", Arc::new(Int64Array::from(vec![1, 2, 3])) as ArrayRef)])
            .unwrap();
    let mut bytes = Vec::new();
    let mut writer = ArrowWriterBuilder::new(&mut bytes, batch.schema())
        .try_build()
        .unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    let root = [0x22, 0, 0x08, STRUCT_KIND];
    let at = bytes
        .windows(4)
        .position(|window| window[0] == root[0] && window[2..] == root[2..])
        .expect("uncompressed footer with a struct root");
    bytes[at + 3] = kind;
    bytes
}

#[test]
fn an_orc_root_that_is_not_a_struct_is_refused_as_unsupported_and_names_the_root() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), "root.orc", orc_with_root_kind(BIGINT_KIND));
    let error = refusal(&path);
    let text = error.to_string();
    assert_eq!(error.kind(), "read-failed", "{text}");
    assert_eq!(tag(&error), "orc-top-level-not-struct", "{text}");
    assert!(
        text.ends_with(
            "Iqleb reads ORC files whose root type is a struct; this file's root is bigint"
        ),
        "{text}"
    );
    assert!(!text.contains("isn't valid"), "{text}");
}

#[cfg(target_os = "linux")]
#[test]
fn an_xls_cut_inside_a_record_is_refused_as_undecodable() {
    let dir = tempfile::tempdir().unwrap();
    let cut = [0x03, 0x02, 0xFF, 0xFF];
    let stream = workbook_stream(&[dimensions(1, 1), number(0, 0), cut.to_vec()]);
    let path = write_file(dir.path(), "cut.xls", container(&stream).bytes());
    let error = refusal(&path);
    let text = error.to_string();
    assert_eq!(error.kind(), "invalid-data", "{text}");
    assert_eq!(tag(&error), "excel-undecodable", "{text}");
    assert!(text.contains("isn't valid — expected XLS: "), "{text}");
    assert!(
        text.ends_with("the Excel reader could not decode this file; it is probably damaged"),
        "{text}"
    );
    assert!(!text.contains("Xls error"), "{text}");
}
