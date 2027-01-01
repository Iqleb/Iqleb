use crate::damaged_data_pages::{mutants, parquet_bytes};

use parquet::basic::Compression;

const DECODER_CLASSES: [&str; 4] = [
    "(not implemented)",
    "(bad data)",
    "(end of file)",
    "(protocol error)",
];

const OVERRUN_SENTENCES: [&str; 2] = [
    "footer metadata declares more structure",
    "page header declares more structure",
];

const VALIDATOR_NAMES: [&str; 9] = [
    "invalid page size",
    "invalid page value count",
    "negative compressed page size",
    "invalid page header length",
    "unsupported page type",
    "invalid v2 level byte length",
    "a page could not be decoded",
    "its page headers could not be validated",
    "column chunk points outside the file",
];

fn sweep(compression: Compression) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let bytes = parquet_bytes(compression);
    [0x01, 0x40, 0xFF]
        .into_iter()
        .flat_map(|xor| mutants(dir.path(), "bad.parquet", &bytes, 0..bytes.len(), xor))
        .map(|(_, error)| error.to_string())
        .collect()
}

#[test]
fn no_damaged_parquet_refusal_ends_in_a_decoder_error_class() {
    for compression in [Compression::UNCOMPRESSED, Compression::SNAPPY] {
        for message in sweep(compression) {
            for class in DECODER_CLASSES {
                assert!(!message.ends_with(class), "{message}");
            }
            for sentence in OVERRUN_SENTENCES {
                assert!(!message.contains(sentence), "{message}");
            }
            for name in VALIDATOR_NAMES {
                assert!(!message.contains(name), "{message}");
            }
        }
    }
}

#[test]
fn a_damaged_footer_or_page_header_is_refused_in_one_sentence_each() {
    let messages = sweep(Compression::UNCOMPRESSED);
    for sentence in [
        "expected Parquet: the footer is damaged",
        "expected Parquet: a page header is damaged",
    ] {
        assert!(
            messages.iter().any(|message| message.ends_with(sentence)),
            "{sentence}"
        );
    }
}

#[test]
fn the_first_page_levels_overrun_seed_is_refused_before_the_decoder_runs() {
    let seed = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fuzz/corpus/parquet_read/page_levels_bit_overrun");
    let dir = tempfile::tempdir().unwrap();
    let path = crate::common::write_file(dir.path(), "seed.parquet", std::fs::read(seed).unwrap());
    let error = crate::damaged_data_pages::convert_error(&path).unwrap();
    assert_eq!(error.kind(), "invalid-data");
    assert!(
        error
            .to_string()
            .ends_with("expected Parquet: the footer is damaged"),
        "{error}"
    );
}
