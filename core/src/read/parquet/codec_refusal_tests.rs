use arrow::error::ArrowError;
use std::path::Path;

use super::errors::page_error;
use crate::IqlebError;

fn page_failure(message: &str) -> IqlebError {
    page_error(
        Path::new("a.parquet"),
        ArrowError::ParquetError(message.into()),
    )
}

#[test]
fn a_codec_the_library_cannot_load_is_refused_by_name_with_its_own_tag() {
    let error = page_failure("NYI: The codec type LZO is not supported yet");
    assert_eq!(error.kind(), "read-failed");
    assert!(error
        .to_string()
        .starts_with("Failed while reading 'a.parquet': the file uses the Parquet codec LZO, "));
    assert!(error
        .fields()
        .contains(&("detailTag", "parquet-codec-unsupported".to_string())));
    assert!(error.fields().contains(&("codec", "LZO".to_string())));
}

#[test]
fn another_not_yet_implemented_message_keeps_the_library_wording() {
    for message in [
        "NYI: Unsupported encoding DELTA_BYTE_ARRAY",
        "NYI: The codec type LZO is almost supported",
    ] {
        let error = page_failure(message);
        assert_eq!(
            error.to_string(),
            format!("Failed while reading 'a.parquet': Parquet argument error: {message}"),
        );
        assert!(error
            .fields()
            .contains(&("detailTag", "foreign".to_string())));
    }
}
