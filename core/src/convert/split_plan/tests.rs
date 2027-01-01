use super::*;
use arrow::array::{RecordBatch, StringArray};
use arrow::datatypes::{DataType, Field, Schema};
use std::sync::Arc;

#[test]
fn a_full_value_continues_directly_after_itself() {
    let schema = Arc::new(Schema::new(vec![Field::new("k", DataType::Utf8, true)]));
    let column = StringArray::from(vec!["a", "b", "a", "a", "a", "a", "b"]);
    let batch = RecordBatch::try_new(schema.clone(), vec![Arc::new(column)]).unwrap();
    let source = read::BatchSource {
        schema,
        total_rows: None,
        bytes_read: None,
        batches: Box::new([Ok(batch.slice(0, 3)), Ok(batch.slice(3, 4))].into_iter()),
        note: None,
        metadata_stats: None,
    };
    let mut split = Split::by_column(0);
    split.rows_per_sheet = 2;
    let mut counted = Vec::new();
    let plan = count(source, split, Path::new("in.csv"), |rows| {
        counted.push(rows)
    })
    .unwrap();
    let sheets: Vec<_> = plan
        .sheets
        .iter()
        .map(|sheet| (sheet.name.as_str(), sheet.rows, sheet.follow_on))
        .collect();
    assert_eq!(
        sheets,
        [
            ("a", 2, false),
            ("a (2)", 2, true),
            ("a (3)", 1, true),
            ("b", 2, false)
        ]
    );
    assert_eq!((plan.rows, plan.values), (Some(7), Some(2)));
    assert_eq!(counted, [3, 4]);
}
