use super::support::*;
use crate::common;
use parquet::basic::Compression;

fn parquet_data_pages(bytes: &[u8]) -> std::ops::Range<usize> {
    let tail = bytes.len() - 8;
    let footer = u32::from_le_bytes(bytes[tail..tail + 4].try_into().unwrap()) as usize;
    4..tail - footer
}

#[test]
fn a_damaged_parquet_data_page_is_refused_in_plain_words_for_every_codec() {
    let dir = tempfile::tempdir().unwrap();
    for compression in [
        Compression::SNAPPY,
        Compression::UNCOMPRESSED,
        Compression::GZIP(Default::default()),
        Compression::ZSTD(Default::default()),
    ] {
        println!("{compression}");
        let bytes = parquet_bytes(compression);
        let found = mutants(
            dir.path(),
            "bad.parquet",
            &bytes,
            parquet_data_pages(&bytes),
            0x40,
        );
        assert_damage_wording(
            &found,
            "expected Parquet: a data page is damaged",
            "parquet-data-page-damaged",
        );
    }
}

#[test]
fn non_utf8_strings_in_parquet_keep_their_refusal_and_an_unsupported_codec_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = parquet_bytes(Compression::UNCOMPRESSED);
    let at = bytes
        .windows(5)
        .position(|window| window == b"name5")
        .unwrap();
    bytes[at] ^= 0x80;
    let path = common::write_file(dir.path(), "utf8.parquet", bytes);
    let error = convert_error(&path).unwrap();
    assert!(
        error
            .to_string()
            .contains("column 'name' holds a string that isn't valid UTF-8"),
        "{error}"
    );

    let bytes = parquet_bytes(Compression::SNAPPY);
    let footer = parquet_data_pages(&bytes).end;
    let found = (footer..bytes.len())
        .filter(|&offset| bytes[offset] == 2)
        .filter_map(|offset| {
            let mut damaged = bytes.clone();
            damaged[offset] = 6;
            convert_error(&common::write_file(dir.path(), "lzo.parquet", damaged))
        })
        .filter(|error| {
            error
                .to_string()
                .contains("the file uses the Parquet codec LZO, which Iqleb can't read")
        })
        .count();
    assert!(found > 0);
}
