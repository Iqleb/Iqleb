use std::path::Path;
use std::sync::Arc;

use arrow::array::RecordBatch;
use arrow::compute::concat_batches;
use arrow::datatypes::{DataType, Field, Schema, SchemaRef};

use super::super::arrow_stream::{decode_json_stream, read_error};
use super::super::flat_stream::{Batches, FlatLines};
use super::lines::open_complete;
use crate::read::encoding::text_io_error;
use crate::read::guard::Budget;
use crate::read::json::{FlatSchema, NestedLedger};
use crate::read::{open_after_bom, text_parallel};

const LINES: usize = 40_000;

fn text(odd_line: &str) -> String {
    (1..=LINES)
        .map(|n| match n {
            30_000 => format!("{odd_line}\n"),
            n if n % 97 == 0 => "\n".to_owned(),
            n if n % 13 == 0 => format!("{{\"half\":-{n}.5, \"id\":{n}}}\r\n"),
            n => format!(
                "{{\"id\":{n},\"half\":{n}.5,\"even\":{},\"text\":\"é{n}\\t\\ud83d\\ude00\"}}\n",
                n % 2 == 0
            ),
        })
        .collect()
}

fn schema() -> SchemaRef {
    Arc::new(Schema::new(vec![
        Field::new("id", DataType::Int64, true),
        Field::new("half", DataType::Float64, true),
        Field::new("even", DataType::Boolean, true),
        Field::new("text", DataType::Utf8, true),
    ]))
}

fn by_arrow(path: &Path) -> Batches {
    let (read_path, value_path) = (path.to_path_buf(), path.to_path_buf());
    decode_json_stream(
        open_after_bom(path).unwrap().reader,
        schema(),
        NestedLedger::new(Budget::for_conversion(path)),
        u64::MAX,
        move |e| text_io_error(&read_path, false, e),
        move |e| read_error(&value_path, e),
    )
    .unwrap()
    .collect()
}

fn flat_lines(path: &Path) -> FlatLines {
    FlatLines {
        path: path.to_path_buf(),
        flat: FlatSchema::new(&schema()).unwrap(),
        budget: Budget::for_conversion(path),
    }
}

fn by_blocks(path: &Path) -> Batches {
    flat_lines(path)
        .stream(open_after_bom(path).unwrap())
        .collect()
}

fn whole(batches: Batches) -> RecordBatch {
    let batches: Vec<RecordBatch> = batches.into_iter().map(Result::unwrap).collect();
    concat_batches(&batches[0].schema(), &batches).unwrap()
}

#[test]
fn blocks_hold_the_rows_arrows_reader_gives_in_the_same_order() {
    let dir = tempfile::tempdir().unwrap();
    let text = text("{}");
    let plain = dir.path().join("t.jsonl");
    std::fs::write(&plain, &text).unwrap();
    let packed = dir.path().join("t.jsonl.zst");
    std::fs::write(&packed, zstd::encode_all(text.as_bytes(), 1).unwrap()).unwrap();
    let expected = whole(by_arrow(&plain));
    assert_eq!(expected.num_rows(), LINES - LINES / 97);
    for path in [plain, packed] {
        let source = open_complete(&path).unwrap();
        assert_eq!(source.schema, schema());
        assert_eq!(whole(source.batches.collect()), expected);
    }
}

#[test]
fn a_block_that_no_longer_fits_the_schema_gives_the_error_of_arrows_reader() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.jsonl");
    for odd in [
        r#"{"id":"word"}"#,
        r#"{"late":1}"#,
        r#"{"id":[1]}"#,
        "{\"id\":",
    ] {
        std::fs::write(&path, text(odd)).unwrap();
        let error = |batches: &Batches| {
            let (last, whole) = batches.split_last().unwrap();
            assert!(whole.iter().all(Result::is_ok), "{odd}");
            last.as_ref().unwrap_err().to_string()
        };
        assert_eq!(error(&by_blocks(&path)), error(&by_arrow(&path)), "{odd}");
    }
}

#[test]
fn a_range_decodes_as_the_same_bytes_in_a_stream() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.jsonl");
    let text = text("{}");
    std::fs::write(&path, &text).unwrap();
    let reader = text_parallel::range_reader(&path, 0, text.len() as u64);
    assert_eq!(
        whole(flat_lines(&path).decode_range(reader)),
        whole(by_arrow(&path))
    );
}
