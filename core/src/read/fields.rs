use arrow::array::{Array, ArrayRef, ArrowPrimitiveType, AsArray, PrimitiveArray, StringArray};
use arrow::compute::{cast, max, min};
use arrow::datatypes::{
    DataType, Date64Type, Decimal128Type, Decimal256Type, Decimal32Type, Decimal64Type,
    DecimalType, Field, TimeUnit, TimestampMillisecondType, TimestampSecondType,
};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

pub(crate) fn decoded_type(data_type: &DataType) -> &DataType {
    match data_type {
        DataType::Dictionary(_, value) => value,
        DataType::RunEndEncoded(_, values) => values.data_type(),
        other => other,
    }
}

pub(crate) const DECIMAL_SCALE_KEY: &str = "iqleb.decimal_scale";

pub(crate) fn decimal_text_field(name: &str, scale: impl std::fmt::Display) -> Field {
    Field::new(name, DataType::Utf8, true).with_metadata(HashMap::from([(
        DECIMAL_SCALE_KEY.to_string(),
        scale.to_string(),
    )]))
}

fn first_outside<T: ArrowPrimitiveType<Native = i64>>(
    array: &PrimitiveArray<T>,
    low: i64,
    high: i64,
) -> Option<i64> {
    let outside = |value: i64| value < low || value > high;
    if !(min(array).is_some_and(outside) || max(array).is_some_and(outside)) {
        return None;
    }
    array.iter().flatten().find(|value| outside(*value))
}

pub(crate) fn refuse_unit_overflow(
    source: &ArrayRef,
    path: &Path,
    column: &str,
) -> Result<(), crate::IqlebError> {
    const MILLIS_PER_DAY: i64 = 86_400_000;
    let first = match source.data_type() {
        DataType::Timestamp(TimeUnit::Second, _) => first_outside(
            source.as_primitive::<TimestampSecondType>(),
            i64::MIN / 1_000_000,
            i64::MAX / 1_000_000,
        )
        .map(|value| ("Timestamp(Second)", value)),
        DataType::Timestamp(TimeUnit::Millisecond, _) => first_outside(
            source.as_primitive::<TimestampMillisecondType>(),
            i64::MIN / 1_000,
            i64::MAX / 1_000,
        )
        .map(|value| ("Timestamp(Millisecond)", value)),
        DataType::Date64 => first_outside(
            source.as_primitive::<Date64Type>(),
            i64::from(i32::MIN) * MILLIS_PER_DAY,
            i64::from(i32::MAX) * MILLIS_PER_DAY + MILLIS_PER_DAY - 1,
        )
        .map(|value| ("Date64", value)),
        _ => None,
    };
    match first {
        Some((datatype, value)) => Err(crate::IqlebError::TemporalOutOfRange {
            path: path.display().to_string(),
            column: column.to_string(),
            datatype,
            value: value.to_string(),
        }),
        None => Ok(()),
    }
}

pub(crate) fn decimal_text(array: &dyn Array) -> Option<ArrayRef> {
    let decoded = decoded_type(array.data_type());
    if decoded != array.data_type() && decoded.is_decimal() {
        return decimal_text(cast(array, decoded).ok()?.as_ref());
    }
    match array.data_type() {
        DataType::Decimal32(_, scale) => {
            Some(exact_text(array.as_primitive::<Decimal32Type>(), *scale))
        }
        DataType::Decimal64(_, scale) => {
            Some(exact_text(array.as_primitive::<Decimal64Type>(), *scale))
        }
        DataType::Decimal128(_, scale) => {
            Some(exact_text(array.as_primitive::<Decimal128Type>(), *scale))
        }
        DataType::Decimal256(_, scale) => {
            Some(exact_text(array.as_primitive::<Decimal256Type>(), *scale))
        }
        _ => None,
    }
}

const MAX_SCALE_PLACES: usize = i8::MIN.unsigned_abs() as usize;

fn exact_text<T: DecimalType>(array: &PrimitiveArray<T>, scale: i8) -> ArrayRef
where
    T::Native: std::fmt::Display,
{
    let places = usize::from(scale.unsigned_abs());
    let text: StringArray = array
        .iter()
        .map(|value| {
            value.map(|value| {
                let rendered = value.to_string();
                let (sign, digits) = rendered
                    .strip_prefix('-')
                    .map_or(("", rendered.as_str()), |digits| ("-", digits));
                if scale <= 0 {
                    if digits == "0" {
                        return rendered;
                    }
                    return format!("{rendered}{}", "0".repeat(places.min(MAX_SCALE_PLACES)));
                }
                let padded = format!("{digits:0>width$}", width = places + 1);
                let point = padded.len() - places;
                format!("{sign}{}.{}", &padded[..point], &padded[point..])
            })
        })
        .collect();
    Arc::new(text)
}

const EXTENSION_METADATA_PREFIX: &str = "ARROW:extension:";

pub(crate) fn retyped_field(source: &Field, target: DataType) -> Field {
    let retyped = *source.data_type() != target;
    let metadata = source
        .metadata()
        .iter()
        .filter(|(key, _)| {
            key.as_str() != DECIMAL_SCALE_KEY
                && !(retyped && key.starts_with(EXTENSION_METADATA_PREFIX))
        })
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    Field::new(source.name(), target, source.is_nullable()).with_metadata(metadata)
}

pub(crate) fn projected_field(source: &Field, target: DataType) -> Field {
    let field = retyped_field(source, target);
    match decoded_type(source.data_type()) {
        DataType::Decimal32(_, scale)
        | DataType::Decimal64(_, scale)
        | DataType::Decimal128(_, scale)
        | DataType::Decimal256(_, scale) => {
            let mut metadata = field.metadata().clone();
            metadata.insert(DECIMAL_SCALE_KEY.to_string(), scale.to_string());
            field.with_metadata(metadata)
        }
        _ => field,
    }
}
