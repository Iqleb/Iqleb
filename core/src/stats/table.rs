use super::column::ColumnAcc;
use super::order::Order;
use super::ColumnStats;
use arrow::array::{Array, RecordBatch};
use arrow::datatypes::Schema;

pub(crate) struct StatsAccumulator {
    columns: Vec<ColumnAcc>,
    rows: u64,
}

impl StatsAccumulator {
    pub(crate) fn new(schema: &Schema, orders: &[Order]) -> Self {
        StatsAccumulator {
            columns: schema
                .fields()
                .iter()
                .enumerate()
                .map(|(idx, f)| {
                    ColumnAcc::new(f.data_type(), orders.get(idx).copied().unwrap_or_default())
                })
                .collect(),
            rows: 0,
        }
    }

    pub(crate) fn observe(&mut self, batch: &RecordBatch) {
        self.rows += batch.num_rows() as u64;
        for (idx, acc) in self.columns.iter_mut().enumerate() {
            if idx < batch.num_columns() {
                acc.observe(batch.column(idx).as_ref());
            }
        }
    }

    pub(crate) fn rows(&self) -> u64 {
        self.rows
    }

    pub(crate) fn finish(self) -> Vec<ColumnStats> {
        self.columns.into_iter().map(ColumnAcc::finish).collect()
    }
}

pub(crate) fn extremes_of(array: &dyn Array) -> (Option<String>, Option<String>) {
    let mut acc = ColumnAcc::new(array.data_type(), Order::Natural);
    acc.observe(array);
    acc.rendered_extremes()
}

pub(crate) fn orders_of(schema: &Schema) -> Vec<Order> {
    schema
        .fields()
        .iter()
        .map(|field| Order::of(field.data_type()))
        .collect()
}
