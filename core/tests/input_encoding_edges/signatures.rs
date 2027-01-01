use super::support::to_tsv;
use std::io::Write;

fn gzip(content: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(content).unwrap();
    encoder.finish().unwrap()
}

#[test]
fn text_between_parquet_markers_with_an_impossible_footer_length_converts() {
    let text = b"PAR1,a\x1b[0m\n1,xxPAR1";
    assert_eq!(
        to_tsv("markers.csv", text, None).unwrap(),
        "PAR1\ta\x1b[0m\n1\txxPAR1\n"
    );
}

#[test]
fn text_that_starts_like_arrow_without_the_closing_marker_converts() {
    assert_eq!(
        to_tsv("arrow.csv", b"ARROW1\0\0,b\n1,2\n", None).unwrap(),
        "ARROW1\0\0\tb\n1\t2\n"
    );
}

#[test]
fn an_orc_file_whose_data_starts_with_readable_text_is_recognised() {
    let bytes = b"ORCreadable text first\x00\x06\x08\x10\x00\x82\xf4\x03\x03ORC\x0a";
    let message = to_tsv("orc.csv", bytes, None).unwrap_err().to_string();
    assert!(message.contains("starts like an ORC file"), "{message}");
}

#[test]
fn bzip2_data_of_every_level_is_recognised_by_its_high_bytes() {
    for level in b'1'..=b'9' {
        let bytes = [b"BZh", &[level][..], b"1AY&SY", &[0xC5; 80]].concat();
        let message = to_tsv("level.csv", bytes, None).unwrap_err().to_string();
        assert!(
            message.contains("it holds bzip2-compressed data; give the file the suffix .csv.bz2"),
            "{message}"
        );
    }
}

#[test]
fn data_compressed_twice_names_the_text_extension_and_says_to_decompress_once() {
    let twice = gzip(&gzip(b"a,b\n1,2\n"));
    let message = to_tsv("twice.csv.gz", twice, None).unwrap_err().to_string();
    assert!(message.contains("a .csv text file"), "{message}");
    assert!(
        message.contains("holds gzip-compressed data again; decompress it once first"),
        "{message}"
    );
}
