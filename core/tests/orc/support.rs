use crate::common::options::options_for;
use crate::orc_support_files::{copy_to, fixture_path};
use arrow::array::{BooleanArray, Int64Array, RecordBatch, StringArray};
use arrow::datatypes::{DataType, Field, Schema};
use iqleb_core::{convert, OutputFormat};
use orc_rust::proto::PostScript;
use orc_rust::ArrowWriterBuilder;
use prost::Message;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(super) fn write_orc(path: &Path) {
    let schema = Arc::new(Schema::new(vec![
        Field::new("id", DataType::Int64, false),
        Field::new("name", DataType::Utf8, true),
        Field::new("active", DataType::Boolean, false),
    ]));
    let batch = RecordBatch::try_new(
        schema.clone(),
        vec![
            Arc::new(Int64Array::from(vec![7, 11])) as _,
            Arc::new(StringArray::from(vec![Some("orc"), None])) as _,
            Arc::new(BooleanArray::from(vec![true, false])) as _,
        ],
    )
    .expect("valid ORC test batch");
    let file = File::create(path).expect("create ORC fixture");
    let mut writer = ArrowWriterBuilder::new(file, schema)
        .with_batch_size(2)
        .try_build()
        .expect("create ORC writer");
    writer.write(&batch).expect("write ORC batch");
    writer.close().expect("close ORC fixture");
}

pub(super) fn read_postscript(bytes: &[u8]) -> (PostScript, usize) {
    let length = *bytes.last().expect("ORC postscript length") as usize;
    let start = bytes.len() - 1 - length;
    let postscript =
        PostScript::decode(&bytes[start..bytes.len() - 1]).expect("decode ORC postscript");
    (postscript, start)
}

pub(super) fn write_with_postscript(path: &Path, mut packed: Vec<u8>, postscript: &PostScript) {
    let bytes = postscript.encode_to_vec();
    packed.extend_from_slice(&bytes);
    packed.push(u8::try_from(bytes.len()).expect("a short ORC postscript"));
    std::fs::write(path, packed).expect("write ORC fixture");
}

pub(super) fn orc_timestamp_fixture(dir: &Path, name: &str) -> PathBuf {
    copy_to(dir, &fixture_path("orc-timestamps", name))
}

pub(super) fn csv_with_notes(input: &Path) -> (String, Vec<String>) {
    let output = input.with_extension("csv");
    let options = options_for(OutputFormat::Csv);
    let report = convert(input, &output, &options, |_| {}).expect("conversion should succeed");
    (
        std::fs::read_to_string(output).expect("read CSV output"),
        report.notes,
    )
}
