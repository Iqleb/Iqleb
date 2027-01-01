use super::pages::own_sentence;
use super::refusals::encode_failure;
use crate::write::Destination;
use parquet::errors::ParquetError;
use std::path::Path;

fn tag_and_text(error: ParquetError) -> (String, String) {
    let mapped = encode_failure(
        Destination {
            path: Path::new("out.parquet"),
            display: Path::new("out.parquet"),
        },
        0,
        1,
        1,
        error,
    );
    let tag = mapped
        .fields()
        .into_iter()
        .find(|(key, _)| *key == "detailTag")
        .map(|(_, value)| value)
        .unwrap();
    (tag, mapped.to_string())
}

#[test]
fn an_encoder_sentence_iqleb_wrote_is_output_refused_with_its_text_unchanged() {
    let (tag, text) = tag_and_text(own_sentence(
        "encoded row group exceeds 8388608 bytes".into(),
    ));
    assert_eq!(tag, "output-refused");
    assert_eq!(
        text,
        "Failed while writing 'out.parquet': Parquet error: encoded row group exceeds 8388608 bytes"
    );
}

#[test]
fn the_parquet_libraries_own_messages_stay_foreign() {
    for error in [
        ParquetError::General("bad schema".into()),
        ParquetError::External("disk full".into()),
    ] {
        assert_eq!(tag_and_text(error).0, "foreign");
    }
}
