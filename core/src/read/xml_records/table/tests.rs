use arrow::array::{Array, AsArray};

use super::*;

fn cells(array: &ArrayRef) -> Vec<Option<Vec<String>>> {
    let texts = |array: &ArrayRef| -> Vec<String> {
        array
            .as_string::<i32>()
            .iter()
            .map(|text| text.unwrap().to_owned())
            .collect()
    };
    (0..array.len())
        .map(|row| {
            array
                .is_valid(row)
                .then(|| match array.as_list_opt::<i32>() {
                    Some(list) => texts(&list.value(row)),
                    None => texts(&array.slice(row, 1)),
                })
        })
        .collect()
}

fn schema_of(lists: &[bool]) -> SchemaRef {
    let mut columns = Columns {
        lists: lists.to_vec(),
        ..Columns::default()
    };
    columns.names = (0..lists.len()).map(|at| format!("c{at}")).collect();
    columns.schema()
}

#[test]
fn every_value_keeps_its_row_and_its_order() {
    let lists = [false, true, false, true];
    let count = |row: usize, at: usize| {
        let held = (row * 7 + at * 5) % 4;
        if lists[at] {
            held
        } else {
            held / 3
        }
    };
    let mut rows = Rows::new(&lists);
    for batch in 0..2 {
        let mut bytes = 0;
        for row in 0..40 {
            let values: Vec<(usize, String)> = (0..3)
                .flat_map(|item| (0..lists.len()).rev().map(move |at| (item, at)))
                .filter(|(item, at)| *item < count(row, *at))
                .map(|(item, at)| (at, format!("{batch}-{row}-{at}-{item}")))
                .collect();
            bytes += 8 * lists.len() + values.iter().map(|(_, value)| value.len()).sum::<usize>();
            rows.push(
                values
                    .into_iter()
                    .map(|(at, value)| (at, Some(value)))
                    .collect(),
            );
            assert_eq!(rows.bytes, bytes);
        }
        assert!(!rows.is_empty());
        let written = rows.finish(&schema_of(&lists)).unwrap();
        assert!(rows.is_empty());
        for at in 0..lists.len() {
            let expected: Vec<Option<Vec<String>>> = (0..40)
                .map(|row| {
                    (count(row, at) > 0).then(|| {
                        (0..count(row, at))
                            .map(|item| format!("{batch}-{row}-{at}-{item}"))
                            .collect()
                    })
                })
                .collect();
            assert_eq!(cells(written.column(at)), expected, "column {at}");
        }
    }
}

#[test]
fn writing_rows_takes_linear_work() {
    let run = |count: usize| {
        let lists: Vec<bool> = (0..count).map(|at| at % 2 == 0).collect();
        let mut rows = Rows::new(&lists);
        STEPS.with(|steps| steps.set(0));
        for at in 0..count {
            let values =
                (0..1 + at % 3).map(|item| ((at * 7 + item) % count, Some(item.to_string())));
            rows.push(values.collect());
        }
        rows.finish(&schema_of(&lists)).unwrap();
        STEPS.with(|steps| steps.get())
    };
    let (small, large) = (run(30), run(240));
    assert!(
        small > 0 && large <= 9 * small,
        "{small} then {large} steps"
    );
}
