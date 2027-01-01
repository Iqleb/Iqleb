use crate::common::error_fields::tag;
use crate::common::options::options_for;
use iqleb_core::{convert, OutputFormat};
use std::io::Write;

#[test]
fn bytes_after_the_end_of_compressed_data_are_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(b"a,b\n1,2\n").unwrap();
    let mut bytes = encoder.finish().unwrap();
    bytes.extend_from_slice(b"junk");
    let input = dir.path().join("t.csv.gz");
    std::fs::write(&input, bytes).unwrap();
    let options = options_for(OutputFormat::Jsonl);
    let error = convert(&input, &dir.path().join("o.jsonl"), &options, |_| {})
        .expect_err("must be refused");
    assert!(error.to_string().contains("extra bytes after the end"));
    assert_eq!(tag(&error).as_deref(), Some("read-refused"), "{error}");
}

#[test]
fn a_caption_text_over_the_size_limit_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("big.srt");
    let line = vec![b'a'; 1 << 20];
    let mut file = std::fs::File::create(&input).unwrap();
    for _ in 0..33 {
        file.write_all(&line).unwrap();
    }
    drop(file);
    let error =
        iqleb_core::subtitle::read_captions(&input, "SRT", None).expect_err("must be refused");
    assert!(error.to_string().contains("larger than 32 MiB"));
    assert_eq!(tag(&error).as_deref(), Some("read-refused"), "{error}");
}
