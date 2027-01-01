use super::*;
use orc_rust::error::{NoTypesSnafu, UnsupportedTypeVariantSnafu};

fn assert_undecodable(error: IqlebError) {
    assert_eq!(error.kind(), "invalid-data", "{error}");
    assert!(
        error
            .fields()
            .contains(&("detailTag", "orc-undecodable".to_string())),
        "{:?}",
        error.fields()
    );
}

#[test]
fn library_errors_are_undecodable_and_system_errors_are_not() {
    let path = Path::new("x.orc");
    let proto = ArrowError::ExternalError(Box::new(NoTypesSnafu.build()));
    assert_undecodable(read_error(path, proto));
    let arrow =
        ArrowError::InvalidArgumentError("Offset of 253 exceeds length of values 170".into());
    assert_undecodable(read_error(path, arrow));
    let deflate = ArrowError::IoError(
        "corrupt deflate stream".into(),
        io::Error::new(io::ErrorKind::InvalidInput, "corrupt deflate stream"),
    );
    assert_undecodable(read_error(path, deflate));
    let os = ArrowError::IoError("disk".into(), io::Error::from_raw_os_error(5));
    assert_eq!(read_error(path, os).kind(), "read-failed");
}

#[test]
fn a_stripe_read_that_fails_in_the_operating_system_keeps_its_message() {
    let path = Path::new("x.orc");
    let os = ArrowError::ExternalError(Box::new(OrcError::IoError {
        source: io::Error::from_raw_os_error(5),
        location: Default::default(),
    }));
    assert_eq!(read_error(path, os).kind(), "read-failed");
    let short = ArrowError::ExternalError(Box::new(OrcError::IoError {
        source: io::Error::from(io::ErrorKind::UnexpectedEof),
        location: Default::default(),
    }));
    assert_undecodable(read_error(path, short));
}

#[test]
fn an_unsupported_type_keeps_its_own_message() {
    let unsupported = ArrowError::ExternalError(Box::new(
        UnsupportedTypeVariantSnafu { msg: "Sorted map" }.build(),
    ));
    let error = read_error(Path::new("x.orc"), unsupported);
    assert_eq!(error.kind(), "read-failed");
    assert!(error.to_string().contains("Sorted map"), "{error}");
}

#[test]
fn a_corrupt_footer_block_of_any_codec_is_undecodable() {
    for compression in [1, 2, 4, 5] {
        let corrupt = [0xffu8; 12];
        let mut framed = ((corrupt.len() as u32) << 1).to_le_bytes()[..3].to_vec();
        framed.extend_from_slice(&corrupt);
        let error = decompress_footer(
            Path::new("x.orc"),
            &framed,
            compression,
            MAX_ORC_METADATA_BYTES,
        )
        .expect_err("corrupt codec data must be refused");
        assert_undecodable(error);
    }
}

#[test]
fn a_snappy_footer_block_with_a_valid_length_and_a_corrupt_body_is_undecodable() {
    let corrupt = [0x05u8, 0xff, 0xff, 0xff, 0xff, 0xff];
    let mut framed = ((corrupt.len() as u32) << 1).to_le_bytes()[..3].to_vec();
    framed.extend_from_slice(&corrupt);
    let error = decompress_footer(Path::new("x.orc"), &framed, 2, MAX_ORC_METADATA_BYTES)
        .expect_err("a corrupt Snappy body must be refused");
    assert_undecodable(error);
}
