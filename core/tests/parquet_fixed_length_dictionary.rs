use crate::common::parquet_footer::csv_of;
use std::path::Path;

const FIXTURE: &str = "parquet-dictionary/device_no_arrow_schema.parquet";
const TYPE_LENGTH_OFFSET: usize = 248;

#[test]
fn a_flipped_type_length_never_changes_the_values() {
    let original = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(FIXTURE),
    )
    .unwrap();
    let expected = csv_of(&original).unwrap();
    let mut refused = 0;
    for bit in 0..8 {
        let mut bytes = original.clone();
        bytes[TYPE_LENGTH_OFFSET] ^= 1 << bit;
        match csv_of(&bytes) {
            Ok(text) => assert_eq!(text, expected, "bit {bit}"),
            Err(error) => {
                refused += 1;
                let message = error.to_string();
                assert!(message.contains("expected Parquet"), "bit {bit}: {message}");
            }
        }
    }
    assert_eq!(refused, 8);
}
