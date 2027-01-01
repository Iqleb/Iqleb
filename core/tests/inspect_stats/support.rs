use crate::common;
use common::parquet_footer::parquet_bytes;
use common::write_file;
use iqleb_core::{convert, inspect, ColumnInfo, ConvertOptions, Inspection, OutputFormat};
use std::path::{Path, PathBuf};

pub(super) fn column<'a>(info: &'a Inspection, name: &str) -> &'a ColumnInfo {
    info.columns
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no column {name} in {:?}", info.columns))
}

pub(super) fn inspect_ok(path: &Path) -> Inspection {
    inspect(path, None).expect("inspect should succeed")
}

pub(super) fn wide_enough_csv(dir: &Path, name: &str, rows: usize) -> PathBuf {
    let mut text = String::from("id,name,score\n");
    for i in 0..rows {
        let label = ["alpha", "beta", "gamma"][i % 3];
        if i % 3 == 2 {
            text.push_str(&format!("{i},{label},\n"));
        } else {
            text.push_str(&format!("{i},{label},{}.5\n", i % 7));
        }
    }
    write_file(dir, name, text)
}

pub(super) fn convert_with(input: &Path, to: OutputFormat, row_group_size: usize) -> PathBuf {
    let output = input.with_extension(to.extension());
    let options = ConvertOptions {
        to,
        row_group_size,
        ..Default::default()
    };
    convert(input, &output, &options, |_| {}).expect("conversion should succeed");
    output
}

pub(super) fn float_parquet(dir: &Path, array: arrow::array::ArrayRef) -> PathBuf {
    let schema = std::sync::Arc::new(arrow::datatypes::Schema::new(vec![
        arrow::datatypes::Field::new("v", array.data_type().clone(), false),
    ]));
    let batch = arrow::record_batch::RecordBatch::try_new(schema, vec![array]).unwrap();
    let path = dir.join("zero.parquet");
    std::fs::write(&path, parquet_bytes(&batch, None)).unwrap();
    path
}
