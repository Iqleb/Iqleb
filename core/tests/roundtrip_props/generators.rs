use chrono::{NaiveDate, NaiveDateTime};
use proptest::prelude::*;

use crate::model::{Cell, ColType, Column, Dataset, Leaf};

pub(crate) fn name_pool() -> Vec<String> {
    [
        "id",
        "عمود",
        "名前",
        "a,b\"c",
        "with\nnewline",
        "  padded  ",
        "emoji 🙂",
        "Case",
        "case",
        "0",
        "true",
        "a_very_long_column_name_that_goes_on_for_a_while_and_then_some",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

pub(crate) fn looks_like_another_type(s: &str) -> bool {
    let t = s.trim();
    if t.is_empty() {
        return false;
    }
    t.parse::<f64>().is_ok()
        || t.parse::<bool>().is_ok()
        || NaiveDate::parse_from_str(t, "%Y-%m-%d").is_ok()
        || NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M:%S%.f").is_ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    Typed,
    FlatGrid,
}

pub(crate) fn any_string(target: Target) -> BoxedStrategy<String> {
    let ch: BoxedStrategy<char> = match target {
        Target::FlatGrid => prop_oneof![
            any::<char>(),
            Just('\0'),
            Just('\r'),
            Just('\t'),
            Just('\n'),
            Just('"'),
            Just(','),
            Just(' '),
            Just('ا'),
            Just('🙂'),
        ]
        .boxed(),
        Target::Typed => prop_oneof![
            any::<char>(),
            Just('\0'),
            Just('"'),
            Just('\\'),
            Just('\n'),
            Just(' '),
            Just('ا'),
            Just('🙂'),
        ]
        .boxed(),
    };
    let strings = prop::collection::vec(ch, 0..6).prop_map(|cs| cs.into_iter().collect::<String>());
    match target {
        Target::Typed => strings.boxed(),
        Target::FlatGrid => strings
            .prop_filter("a flat grid retypes look-alike text", |s| {
                !looks_like_another_type(s)
            })
            .boxed(),
    }
}

pub(crate) const MIN_DATE_DAYS: i32 = -719_162;
pub(crate) const MAX_DATE_DAYS: i32 = 2_932_896;
pub(crate) const MIN_TIMESTAMP_US: i64 = -62_135_596_800_000_000;
pub(crate) const MAX_TIMESTAMP_US: i64 = 253_402_300_799_999_999;
pub(crate) const EXCEL_EXACT_INT: i64 = 9_007_199_254_740_992;
pub(crate) const LONGEST_SPREADSHEET_NUMBER: i64 = 999_999_999_999_999;

pub(crate) fn any_int(target: Target) -> BoxedStrategy<i64> {
    match target {
        Target::Typed => prop_oneof![
            Just(i64::MAX),
            Just(i64::MIN),
            Just(0),
            Just(-1),
            Just(EXCEL_EXACT_INT + 1),
            any::<i64>(),
            -1000i64..1000,
        ]
        .boxed(),
        Target::FlatGrid => prop_oneof![
            Just(LONGEST_SPREADSHEET_NUMBER),
            Just(-LONGEST_SPREADSHEET_NUMBER),
            Just(0),
            Just(-1),
            -LONGEST_SPREADSHEET_NUMBER..=LONGEST_SPREADSHEET_NUMBER,
            -1000i64..1000,
        ]
        .boxed(),
    }
}

pub(crate) fn any_float() -> BoxedStrategy<f64> {
    prop_oneof![
        Just(0.0f64),
        Just(-0.0),
        Just(0.1 + 0.2),
        Just(f64::MIN_POSITIVE),
        Just(5e-324),
        Just(1e300),
        Just(-1e-300),
        Just(1.0),
        any::<f64>().prop_filter("finite", |f| f.is_finite()),
        (-1e6f64..1e6),
    ]
    .boxed()
}

pub(crate) fn any_timestamp(target: Target) -> BoxedStrategy<i64> {
    match target {
        Target::Typed => prop_oneof![
            Just(0i64),
            Just(-1),
            Just(MIN_TIMESTAMP_US),
            Just(MAX_TIMESTAMP_US),
            MIN_TIMESTAMP_US..=MAX_TIMESTAMP_US,
        ]
        .boxed(),
        Target::FlatGrid => prop_oneof![
            Just(0i64),
            Just(1),
            Just(-1),
            Just(MIN_TIMESTAMP_US),
            Just(MAX_TIMESTAMP_US),
            Just(253_402_300_799_000_000),
            MIN_TIMESTAMP_US..=MAX_TIMESTAMP_US,
        ]
        .boxed(),
    }
}

pub(crate) fn any_leaf_value(leaf: Leaf, target: Target) -> BoxedStrategy<Cell> {
    match leaf {
        Leaf::Int => any_int(target).prop_map(Cell::Int).boxed(),
        Leaf::Float => any_float().prop_map(Cell::Float).boxed(),
        Leaf::Str => any_string(target).prop_map(Cell::Str).boxed(),
        Leaf::Bool => any::<bool>().prop_map(Cell::Bool).boxed(),
        Leaf::Timestamp => any_timestamp(target).prop_map(Cell::Timestamp).boxed(),
        Leaf::Date => (MIN_DATE_DAYS..=MAX_DATE_DAYS).prop_map(Cell::Date).boxed(),
    }
}

pub(crate) fn any_leaf_cell(leaf: Leaf, target: Target) -> BoxedStrategy<Cell> {
    prop_oneof![
        1 => Just(Cell::Null),
        4 => any_leaf_value(leaf, target),
    ]
    .boxed()
}

pub(crate) fn any_leaf() -> impl Strategy<Value = Leaf> {
    prop_oneof![
        Just(Leaf::Int),
        Just(Leaf::Float),
        Just(Leaf::Str),
        Just(Leaf::Bool),
        Just(Leaf::Timestamp),
        Just(Leaf::Date),
    ]
}

pub(crate) fn any_col_type() -> BoxedStrategy<ColType> {
    let fields = prop::sample::subsequence(["n", "w", "z"].map(String::from).to_vec(), 1..=3)
        .prop_flat_map(|names| {
            prop::collection::vec(any_leaf(), names.len())
                .prop_map(move |leaves| names.iter().cloned().zip(leaves).collect::<Vec<_>>())
        });
    prop_oneof![
        3 => any_leaf().prop_map(ColType::Scalar),
        1 => fields.prop_map(ColType::Struct),
        1 => any_leaf().prop_map(ColType::List),
    ]
    .boxed()
}

pub(crate) fn any_cells(ty: ColType, rows: usize, target: Target) -> BoxedStrategy<Vec<Cell>> {
    let cells: BoxedStrategy<Vec<Cell>> = match ty.clone() {
        ColType::Scalar(leaf) => prop::collection::vec(any_leaf_cell(leaf, target), rows).boxed(),
        ColType::Struct(fields) => prop::collection::vec(
            prop_oneof![
                1 => Just(Cell::Null),
                6 => fields
                    .iter()
                    .map(|(_, leaf)| any_leaf_cell(*leaf, target))
                    .collect::<Vec<_>>()
                    .prop_map(Cell::Struct),
            ],
            rows,
        )
        .boxed(),
        ColType::List(leaf) => prop::collection::vec(
            prop_oneof![
                1 => Just(Cell::Null),
                6 => prop::collection::vec(any_leaf_cell(leaf, target), 0..4).prop_map(Cell::List),
            ],
            rows,
        )
        .boxed(),
    };
    if target == Target::Typed {
        return cells;
    }
    cells
        .prop_filter(
            "a flat grid types a column, not a cell",
            move |cells| match &ty {
                ColType::Scalar(Leaf::Float) => {
                    cells.iter().all(Cell::is_null)
                        || cells
                            .iter()
                            .any(|c| matches!(c, Cell::Float(f) if f.fract() != 0.0))
                }
                ColType::Scalar(Leaf::Timestamp) => cells.iter().all(Cell::is_null)
                    || cells.iter().any(
                        |c| matches!(c, Cell::Timestamp(us) if us.rem_euclid(86_400_000_000) != 0),
                    ),
                _ => true,
            },
        )
        .boxed()
}

pub(crate) fn any_dataset(target: Target) -> impl Strategy<Value = Dataset> {
    (prop::sample::subsequence(name_pool(), 1..=4), 1usize..=6).prop_flat_map(
        move |(names, rows)| {
            prop::collection::vec(any_col_type(), names.len()).prop_flat_map(move |types| {
                let names = names.clone();
                types
                    .iter()
                    .map(|ty| any_cells(ty.clone(), rows, target))
                    .collect::<Vec<_>>()
                    .prop_map(move |all_cells| Dataset {
                        columns: names
                            .iter()
                            .cloned()
                            .zip(types.clone())
                            .zip(all_cells)
                            .map(|((name, ty), cells)| Column { name, ty, cells })
                            .collect(),
                    })
            })
        },
    )
}

pub(crate) fn any_flat_grid_dataset() -> impl Strategy<Value = Dataset> {
    any_dataset(Target::FlatGrid)
}
