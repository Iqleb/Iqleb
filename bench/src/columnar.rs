use crate::{
    NESTED_FALLBACK_PRECISION, NESTED_FALLBACK_ROWS, NESTED_FALLBACK_SCALE, NESTED_WIDE_CELL_ITEMS,
    NESTED_WIDE_CELL_ROWS,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use arrow::array::{
    ArrayRef, Decimal128Builder, Float64Builder, Int64Builder, ListArray, RecordBatch,
    StringBuilder, StructArray,
};
use arrow::buffer::{NullBuffer, OffsetBuffer};
use arrow::datatypes::{DataType, Field, Fields, Schema};
use iqleb_core::OutputFormat;

use crate::csv::long_csv;
use crate::support::{converted, ensure, word, Rng};

pub fn long_parquet() -> PathBuf {
    converted("long.parquet", long_csv(), OutputFormat::Parquet)
}

fn nested_item_fields(price: DataType) -> Fields {
    vec![
        Field::new("sku", DataType::Utf8, true),
        Field::new("qty", DataType::Int64, true),
        Field::new("unit_price", price, true),
    ]
    .into()
}

enum PriceBuilder {
    Decimal(Decimal128Builder),
    Float(Float64Builder),
}

impl PriceBuilder {
    fn data_type(&self) -> DataType {
        match self {
            PriceBuilder::Decimal(_) => {
                DataType::Decimal128(NESTED_FALLBACK_PRECISION, NESTED_FALLBACK_SCALE)
            }
            PriceBuilder::Float(_) => DataType::Float64,
        }
    }

    fn append(&mut self, units: i128) {
        match self {
            PriceBuilder::Decimal(b) => b.append_value(units),
            PriceBuilder::Float(b) => {
                b.append_value(units as f64 / 10_f64.powi(NESTED_FALLBACK_SCALE as i32))
            }
        }
    }

    fn finish(&mut self) -> ArrayRef {
        match self {
            PriceBuilder::Decimal(b) => Arc::new(b.finish()),
            PriceBuilder::Float(b) => Arc::new(b.finish()),
        }
    }
}

struct LineItemBuilder {
    sku: StringBuilder,
    qty: Int64Builder,
    price: PriceBuilder,
    offsets: Vec<i32>,
    present: Vec<bool>,
    len: i32,
}

impl LineItemBuilder {
    fn new(price: PriceBuilder) -> Self {
        Self {
            sku: StringBuilder::new(),
            qty: Int64Builder::new(),
            price,
            offsets: vec![0],
            present: Vec::new(),
            len: 0,
        }
    }

    fn push_item(&mut self, sku: &str, qty: i64, price_units: i128) {
        self.sku.append_value(sku);
        self.qty.append_value(qty);
        self.price.append(price_units);
        self.len += 1;
    }

    fn finish_row(&mut self, present: bool) {
        self.offsets.push(self.len);
        self.present.push(present);
    }

    fn finish(mut self) -> ArrayRef {
        let fields = nested_item_fields(self.price.data_type());
        let items = StructArray::new(
            fields.clone(),
            vec![
                Arc::new(self.sku.finish()) as ArrayRef,
                Arc::new(self.qty.finish()) as ArrayRef,
                self.price.finish(),
            ],
            None,
        );
        Arc::new(ListArray::new(
            Arc::new(Field::new("item", DataType::Struct(fields), true)),
            OffsetBuffer::new(self.offsets.into()),
            Arc::new(items),
            Some(NullBuffer::from(self.present)),
        ))
    }
}

fn nested_line_item_batch(
    price: PriceBuilder,
    rows: usize,
    items_per_row: &dyn Fn(&mut Rng) -> (usize, bool),
    seed: u64,
) -> RecordBatch {
    let mut rng = Rng::new(seed);
    let mut ids = Int64Builder::new();
    let mut notes = StringBuilder::new();
    let mut items = LineItemBuilder::new(price);

    for row in 0..rows {
        ids.append_value(row as i64);
        notes.append_value(word(&mut rng));
        let (count, present) = items_per_row(&mut rng);
        if present {
            for item in 0..count {
                let sku = format!("{}-{:05}", word(&mut rng), rng.below(100_000));
                let units = rng.below(9_999_999) as i128 + item as i128;
                items.push_item(&sku, 1 + rng.below(9) as i64, units);
            }
        }
        items.finish_row(present);
    }

    let items = items.finish();
    let schema = Arc::new(Schema::new(vec![
        Field::new("id", DataType::Int64, true),
        Field::new("note", DataType::Utf8, true),
        Field::new("line_items", items.data_type().clone(), true),
    ]));
    RecordBatch::try_new(
        schema,
        vec![
            Arc::new(ids.finish()) as ArrayRef,
            Arc::new(notes.finish()) as ArrayRef,
            items,
        ],
    )
    .expect("the nested corpus batch is well formed")
}

fn write_parquet(path: &Path, batch: &RecordBatch) {
    let file = fs::File::create(path).expect("create parquet corpus file");
    let mut writer = parquet::arrow::ArrowWriter::try_new(file, batch.schema(), None)
        .expect("open the parquet corpus writer");
    writer.write(batch).expect("write the parquet corpus batch");
    writer.close().expect("close the parquet corpus writer");
}

fn write_arrow_ipc(path: &Path, batch: &RecordBatch) {
    let file = fs::File::create(path).expect("create arrow corpus file");
    let mut writer = arrow::ipc::writer::FileWriter::try_new(file, batch.schema_ref())
        .expect("open the arrow corpus writer");
    writer.write(batch).expect("write the arrow corpus batch");
    writer.finish().expect("close the arrow corpus writer");
}

fn decimal_price() -> PriceBuilder {
    PriceBuilder::Decimal(
        Decimal128Builder::new()
            .with_precision_and_scale(NESTED_FALLBACK_PRECISION, NESTED_FALLBACK_SCALE)
            .expect("the declared decimal precision and scale are valid"),
    )
}

fn float_price() -> PriceBuilder {
    PriceBuilder::Float(Float64Builder::new())
}

fn skewed_items(rng: &mut Rng) -> (usize, bool) {
    if rng.below(100) < 8 {
        (50 + rng.below(250) as usize, true)
    } else if rng.below(100) < 5 {
        (0, false)
    } else {
        (rng.below(4) as usize, true)
    }
}

fn wide_items(_rng: &mut Rng) -> (usize, bool) {
    (NESTED_WIDE_CELL_ITEMS, true)
}

pub fn parquet_nested_decimal() -> PathBuf {
    ensure("nested-decimal.parquet", |path| {
        let batch =
            nested_line_item_batch(decimal_price(), NESTED_FALLBACK_ROWS, &skewed_items, 31);
        write_parquet(path, &batch);
    })
}

pub fn parquet_nested_float() -> PathBuf {
    ensure("nested-float.parquet", |path| {
        let batch = nested_line_item_batch(float_price(), NESTED_FALLBACK_ROWS, &skewed_items, 31);
        write_parquet(path, &batch);
    })
}

pub fn arrow_nested_decimal() -> PathBuf {
    ensure("nested-decimal.arrow", |path| {
        let batch =
            nested_line_item_batch(decimal_price(), NESTED_FALLBACK_ROWS, &skewed_items, 31);
        write_arrow_ipc(path, &batch);
    })
}

pub fn parquet_nested_wide_cell() -> PathBuf {
    ensure("nested-wide-cell.parquet", |path| {
        let batch = nested_line_item_batch(decimal_price(), NESTED_WIDE_CELL_ROWS, &wide_items, 37);
        write_parquet(path, &batch);
    })
}

pub fn parquet_nested_wide_cell_float() -> PathBuf {
    ensure("nested-wide-cell-float.parquet", |path| {
        let batch = nested_line_item_batch(float_price(), NESTED_WIDE_CELL_ROWS, &wide_items, 37);
        write_parquet(path, &batch);
    })
}
