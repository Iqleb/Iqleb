use super::*;
use arrow::array::{
    ArrayRef, Date32Array, TimestampMicrosecondArray, TimestampMillisecondArray,
    TimestampNanosecondArray, TimestampSecondArray,
};

fn lines(array: ArrayRef) -> String {
    let schema = Schema::new(vec![Field::new("at", array.data_type().clone(), true)]);
    let batch = RecordBatch::try_new(Arc::new(schema.clone()), vec![array]).unwrap();
    write_text(source(schema, vec![batch]), b',')
}

#[test]
fn a_timestamp_keeps_the_fraction_digits_it_needs_in_groups_of_three() {
    assert_eq!(
        lines(Arc::new(TimestampSecondArray::from(vec![Some(-1), None]))),
        "at\n1969-12-31T23:59:59\n\"\"\n"
    );
    assert_eq!(
        lines(Arc::new(TimestampMillisecondArray::from(vec![
            1_700_000_000_000,
            1_700_000_000_120,
        ]))),
        "at\n2023-11-14T22:13:20\n2023-11-14T22:13:20.120\n"
    );
    assert_eq!(
        lines(Arc::new(TimestampMicrosecondArray::from(vec![
            0,
            1_700_000_000_120_000,
            1_700_000_000_000_001,
            -1,
        ]))),
        "at\n1970-01-01T00:00:00\n2023-11-14T22:13:20.120\n2023-11-14T22:13:20.000001\n\
         1969-12-31T23:59:59.999999\n"
    );
    assert_eq!(
        lines(Arc::new(TimestampNanosecondArray::from(vec![
            1_700_000_000_000_001_000,
            1_700_000_000_000_000_001,
        ]))),
        "at\n2023-11-14T22:13:20.000001\n2023-11-14T22:13:20.000000001\n"
    );
}

#[test]
fn the_first_and_last_allowed_years_have_four_digits() {
    assert_eq!(
        lines(Arc::new(TimestampMicrosecondArray::from(vec![
            -62_135_596_800_000_000,
            253_402_300_799_999_999,
        ]))),
        "at\n0001-01-01T00:00:00\n9999-12-31T23:59:59.999999\n"
    );
    assert_eq!(
        lines(Arc::new(Date32Array::from(vec![
            -719_162, 19_000, 2_932_896
        ]))),
        "at\n0001-01-01\n2022-01-08\n9999-12-31\n"
    );
}
