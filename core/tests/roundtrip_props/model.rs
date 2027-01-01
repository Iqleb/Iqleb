use chrono::{DateTime, NaiveDate};
use serde_json::{Map, Number, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Leaf {
    Int,
    Float,
    Str,
    Bool,
    Timestamp,
    Date,
}

#[derive(Debug, Clone)]
pub(crate) enum ColType {
    Scalar(Leaf),
    Struct(Vec<(String, Leaf)>),
    List(Leaf),
}

#[derive(Debug, Clone)]
pub(crate) enum Cell {
    Null,
    Int(i64),
    Float(f64),
    Str(String),
    Bool(bool),
    Timestamp(i64),
    Date(i32),
    Struct(Vec<Cell>),
    List(Vec<Cell>),
}

impl Cell {
    pub(crate) fn is_null(&self) -> bool {
        matches!(self, Cell::Null)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Column {
    pub(crate) name: String,
    pub(crate) ty: ColType,
    pub(crate) cells: Vec<Cell>,
}

#[derive(Debug, Clone)]
pub(crate) struct Dataset {
    pub(crate) columns: Vec<Column>,
}

impl Dataset {
    pub(crate) fn rows(&self) -> usize {
        self.columns.first().map_or(0, |c| c.cells.len())
    }
}

pub(crate) fn expected_json(cell: &Cell) -> Value {
    match cell {
        Cell::Null => Value::Null,
        Cell::Int(i) => Value::Number(Number::from(*i)),
        Cell::Float(f) => Number::from_f64(*f).map_or(Value::Null, Value::Number),
        Cell::Str(s) => Value::String(s.clone()),
        Cell::Bool(b) => Value::Bool(*b),
        Cell::Timestamp(us) => Value::String(format_timestamp(*us)),
        Cell::Date(days) => Value::String(epoch_date(*days).to_string()),
        Cell::Struct(_) | Cell::List(_) => unreachable!("nested cells go through expected_json_in"),
    }
}

pub(crate) fn expected_json_in(ty: &ColType, cell: &Cell) -> Value {
    match (ty, cell) {
        (_, Cell::Null) => Value::Null,
        (ColType::Struct(fields), Cell::Struct(values)) => Value::Object(
            fields
                .iter()
                .zip(values)
                .map(|((name, _), v)| (name.clone(), expected_json(v)))
                .collect::<Map<String, Value>>(),
        ),
        (ColType::List(_), Cell::List(items)) => {
            Value::Array(items.iter().map(expected_json).collect())
        }
        (_, scalar) => expected_json(scalar),
    }
}

pub(crate) fn format_timestamp(us: i64) -> String {
    DateTime::from_timestamp_micros(us)
        .expect("generated timestamps stay inside chrono's range")
        .naive_utc()
        .format("%Y-%m-%dT%H:%M:%S%.f")
        .to_string()
}

pub(crate) fn epoch_date(days: i32) -> NaiveDate {
    NaiveDate::from_ymd_opt(1970, 1, 1)
        .expect("1970-01-01 is a date")
        .checked_add_signed(chrono::Duration::days(days as i64))
        .expect("generated dates stay inside chrono's range")
}

pub(crate) fn expected_row_text(
    dataset: &Dataset,
    row: usize,
    cell_of: impl Fn(&Column, usize) -> Value,
) -> String {
    let object: Map<String, Value> = dataset
        .columns
        .iter()
        .map(|c| (c.name.clone(), cell_of(c, row)))
        .collect();
    serde_json::to_string(&Value::Object(object)).expect("the oracle serializes")
}
