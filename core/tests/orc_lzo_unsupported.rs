use crate::common::options::options_for;
use crate::orc_support_files::with_tail;
use iqleb_core::{convert, OutputFormat};
use orc_rust::proto::{CompressionKind, PostScript};

fn assert_lzo_refused(footer: &[u8], metadata: &[u8]) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lzo.orc");
    let postscript = PostScript {
        compression: Some(CompressionKind::Lzo.into()),
        compression_block_size: Some(256 * 1024),
        magic: Some("ORC".to_string()),
        ..Default::default()
    };
    let bytes = with_tail(b"ORC".to_vec(), metadata, footer, postscript);
    std::fs::write(&path, bytes).expect("write ORC fixture");
    let options = options_for(OutputFormat::Csv);
    let error = convert(&path, &dir.path().join("out.csv"), &options, |_| {})
        .expect_err("an LZO file is refused");
    assert_eq!(error.kind(), "read-failed", "{error}");
    assert!(
        error
            .fields()
            .contains(&("detailTag", "orc-codec-unsupported".to_string())),
        "{:?}",
        error.fields()
    );
    assert!(error.fields().contains(&("codec", "LZO".to_string())));
    let text = error.to_string();
    assert!(
        text.contains("the ORC compression LZO, which Iqleb can't read"),
        "{text}"
    );
    assert!(!text.contains("damaged"), "{text}");
}

#[test]
fn an_lzo_file_whose_sections_are_compressed_blocks_is_refused_as_unsupported() {
    assert_lzo_refused(&[0x08, 0, 0, 1, 2, 3, 4], &[0x08, 0, 0, 1, 2, 3, 4]);
}

#[test]
fn an_lzo_file_whose_sections_are_stored_uncompressed_is_refused_as_unsupported() {
    assert_lzo_refused(&[0x03, 0, 0, 0x22, 0], &[]);
}

#[test]
fn an_lzo_file_with_a_compressed_metadata_block_and_a_stored_footer_is_refused_as_unsupported() {
    assert_lzo_refused(&[0x05, 0, 0, 0x22, 0], &[0x08, 0, 0, 1, 2, 3, 4]);
}
