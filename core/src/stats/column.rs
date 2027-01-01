use super::cell::marked_cell_string;
use super::order::{compare_decimals, duration_nanos, Order};
use super::ColumnStats;
use crate::inspect::cap_sample_cell;
use arrow::array::{
    Array, BooleanArray, Date32Array, Float64Array, Int64Array, StringArray,
    TimestampMicrosecondArray, UInt64Array,
};
use arrow::datatypes::{DataType, TimeUnit};
use std::cmp::Ordering;
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

pub(super) const DISTINCT_CAP: usize = 1024;

pub(super) struct ColumnAcc {
    data_type: DataType,
    kind: Kind,
    null_count: u64,
    extremes: Extremes,
    distinct: DistinctSet,
    capped: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Int,
    UInt,
    Float,
    Bool,
    Str,
    Date,
    Timestamp,
    Decimal,
    Duration,
    Opaque,
}

impl Kind {
    fn of(dt: &DataType, order: Order) -> Self {
        match (dt, order) {
            (DataType::Utf8, Order::Decimal) => return Kind::Decimal,
            (DataType::Utf8, Order::Duration) => return Kind::Duration,
            _ => {}
        }
        match dt {
            DataType::Int64 => Kind::Int,
            DataType::UInt64 => Kind::UInt,
            DataType::Float64 => Kind::Float,
            DataType::Boolean => Kind::Bool,
            DataType::Utf8 => Kind::Str,
            DataType::Date32 => Kind::Date,
            DataType::Timestamp(TimeUnit::Microsecond, None) => Kind::Timestamp,
            _ => Kind::Opaque,
        }
    }
}

enum Extremes {
    Unseen,
    Int(i64, i64),
    UInt(u64, u64),
    Float(f64, f64),
    Bool(bool, bool),
    Str(String, String),
}

enum DistinctSet {
    Numeric(HashSet<u64>),
    Text(HashSet<String>),
    Off,
}

impl DistinctSet {
    fn len(&self) -> usize {
        match self {
            DistinctSet::Numeric(set) => set.len(),
            DistinctSet::Text(set) => set.len(),
            DistinctSet::Off => 0,
        }
    }
}

impl ColumnAcc {
    pub(super) fn new(data_type: &DataType, order: Order) -> Self {
        let kind = Kind::of(data_type, order);
        let distinct = match kind {
            Kind::Str | Kind::Decimal | Kind::Duration => DistinctSet::Text(HashSet::new()),
            Kind::Opaque => DistinctSet::Off,
            _ => DistinctSet::Numeric(HashSet::new()),
        };
        ColumnAcc {
            data_type: data_type.clone(),
            kind,
            null_count: 0,
            extremes: Extremes::Unseen,
            distinct,
            capped: false,
        }
    }

    pub(super) fn observe(&mut self, array: &dyn Array) {
        self.null_count += array.null_count() as u64;
        macro_rules! see {
            ($array:ty, $value:ident => $see:expr) => {
                if let Some(a) = array.as_any().downcast_ref::<$array>() {
                    for i in 0..a.len() {
                        if a.is_valid(i) {
                            let $value = a.value(i);
                            $see;
                        }
                    }
                }
            };
        }
        match self.kind {
            Kind::Int => see!(Int64Array, v => self.see_int(v)),
            Kind::UInt => see!(UInt64Array, v => self.see_uint(v)),
            Kind::Date => see!(Date32Array, v => self.see_int(v as i64)),
            Kind::Timestamp => see!(TimestampMicrosecondArray, v => self.see_int(v)),
            Kind::Float => see!(Float64Array, v => self.see_float(v)),
            Kind::Bool => see!(BooleanArray, v => self.see_bool(v)),
            Kind::Str | Kind::Decimal | Kind::Duration => see!(StringArray, v => self.see_str(v)),
            Kind::Opaque => {}
        }
    }

    fn see_int(&mut self, v: i64) {
        self.extremes = match std::mem::replace(&mut self.extremes, Extremes::Unseen) {
            Extremes::Int(lo, hi) => Extremes::Int(lo.min(v), hi.max(v)),
            _ => Extremes::Int(v, v),
        };
        self.note_numeric(v as u64);
    }

    fn see_uint(&mut self, v: u64) {
        self.extremes = match std::mem::replace(&mut self.extremes, Extremes::Unseen) {
            Extremes::UInt(lo, hi) => Extremes::UInt(lo.min(v), hi.max(v)),
            _ => Extremes::UInt(v, v),
        };
        self.note_numeric(v);
    }

    fn see_float(&mut self, v: f64) {
        let v = if v == 0.0 { 0.0 } else { v };
        if !v.is_nan() {
            self.extremes = match std::mem::replace(&mut self.extremes, Extremes::Unseen) {
                Extremes::Float(lo, hi) => Extremes::Float(lo.min(v), hi.max(v)),
                _ => Extremes::Float(v, v),
            };
        }
        let bits = if v.is_nan() {
            f64::NAN.to_bits()
        } else {
            v.to_bits()
        };
        self.note_numeric(bits);
    }

    fn see_bool(&mut self, v: bool) {
        self.extremes = match std::mem::replace(&mut self.extremes, Extremes::Unseen) {
            Extremes::Bool(lo, hi) => Extremes::Bool(lo & v, hi | v),
            _ => Extremes::Bool(v, v),
        };
        self.note_numeric(v as u64);
    }

    fn see_str(&mut self, v: &str) {
        self.extremes = match std::mem::replace(&mut self.extremes, Extremes::Unseen) {
            Extremes::Str(lo, hi) => {
                let lo = if self.compare(v, &lo).is_lt() {
                    v.to_string()
                } else {
                    lo
                };
                let hi = if self.compare(v, &hi).is_gt() {
                    v.to_string()
                } else {
                    hi
                };
                Extremes::Str(lo, hi)
            }
            _ => Extremes::Str(v.to_string(), v.to_string()),
        };
        if self.capped {
            return;
        }
        if let DistinctSet::Text(set) = &mut self.distinct {
            if set.len() < DISTINCT_CAP || set.contains(v) {
                set.insert(v.to_string());
            } else {
                self.capped = true;
            }
        }
    }

    fn compare(&self, a: &str, b: &str) -> Ordering {
        let ordered = match self.kind {
            Kind::Decimal => compare_decimals(a, b),
            Kind::Duration => duration_nanos(a)
                .zip(duration_nanos(b))
                .map(|(a, b)| a.cmp(&b)),
            _ => None,
        };
        ordered.unwrap_or_else(|| a.cmp(b))
    }

    fn note_numeric(&mut self, key: u64) {
        if self.capped {
            return;
        }
        if let DistinctSet::Numeric(set) = &mut self.distinct {
            if set.len() < DISTINCT_CAP || set.contains(&key) {
                set.insert(key);
            } else {
                self.capped = true;
            }
        }
    }

    pub(super) fn rendered_extremes(&self) -> (Option<String>, Option<String>) {
        let (min, max): (Arc<dyn Array>, Arc<dyn Array>) = match &self.extremes {
            Extremes::Unseen => return (None, None),
            Extremes::Int(lo, hi) => match self.data_type {
                DataType::Date32 => (
                    Arc::new(Date32Array::from(vec![*lo as i32])),
                    Arc::new(Date32Array::from(vec![*hi as i32])),
                ),
                DataType::Timestamp(TimeUnit::Microsecond, None) => (
                    Arc::new(TimestampMicrosecondArray::from(vec![*lo])),
                    Arc::new(TimestampMicrosecondArray::from(vec![*hi])),
                ),
                _ => (
                    Arc::new(Int64Array::from(vec![*lo])),
                    Arc::new(Int64Array::from(vec![*hi])),
                ),
            },
            Extremes::UInt(lo, hi) => (
                Arc::new(UInt64Array::from(vec![*lo])),
                Arc::new(UInt64Array::from(vec![*hi])),
            ),
            Extremes::Float(lo, hi) => (
                Arc::new(Float64Array::from(vec![*lo])),
                Arc::new(Float64Array::from(vec![*hi])),
            ),
            Extremes::Bool(lo, hi) => (
                Arc::new(BooleanArray::from(vec![*lo])),
                Arc::new(BooleanArray::from(vec![*hi])),
            ),
            Extremes::Str(lo, hi) => (
                Arc::new(StringArray::from(vec![lo.clone()])),
                Arc::new(StringArray::from(vec![hi.clone()])),
            ),
        };
        let render = |array: &dyn Array| {
            cap_sample_cell(
                marked_cell_string(array, 0, Path::new("<statistics>"), "<stats>")
                    .ok()
                    .flatten(),
            )
        };
        (render(min.as_ref()), render(max.as_ref()))
    }

    pub(super) fn finish(self) -> ColumnStats {
        let (min, max) = self.rendered_extremes();
        let counts_distinct = !matches!(self.distinct, DistinctSet::Off);
        ColumnStats {
            null_count: Some(self.null_count),
            min,
            max,
            distinct: counts_distinct.then(|| self.distinct.len() as u64),
            distinct_exact: counts_distinct && !self.capped,
        }
    }
}
