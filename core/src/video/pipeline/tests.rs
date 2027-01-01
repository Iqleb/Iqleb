use super::{encode_failure, read_failure};
use crate::video::CodecError;
use crate::IqlebError;
use std::path::Path;

fn tag(error: &IqlebError) -> Option<String> {
    error
        .fields()
        .into_iter()
        .find(|(key, _)| *key == "detailTag")
        .map(|(_, value)| value)
}

#[test]
fn a_damaged_or_unsupported_stream_is_tagged_as_ours() {
    for error in [
        CodecError::Damaged("the stream header is damaged".into()),
        CodecError::Unsupported("the stream layout is not supported".into()),
    ] {
        let read = read_failure(Path::new("in.bin"), error);
        let read: IqlebError = read.into();
        assert_eq!(tag(&read).as_deref(), Some("media-refused"), "{read}");
    }
}

#[test]
fn an_encoder_sentence_is_tagged_as_ours() {
    for error in [
        CodecError::Damaged("the stream has no configuration to write".into()),
        CodecError::Unsupported("the layout has no encoder".into()),
    ] {
        let failure = encode_failure(Path::new("out.bin"), error);
        assert_eq!(tag(&failure).as_deref(), Some("media-refused"), "{failure}");
    }
}

#[test]
fn an_operating_system_error_stays_foreign() {
    let failure = encode_failure(
        Path::new("out.bin"),
        CodecError::Io(std::io::Error::from_raw_os_error(28)),
    );
    assert_eq!(tag(&failure).as_deref(), Some("foreign"), "{failure}");
}

#[test]
fn memory_charges_check_each_request_and_keep_the_largest_even_on_refusal() {
    let path = Path::new("source");
    let mut ledger = super::Ledger {
        budget: 10,
        peak: 0,
    };
    for bytes in [6, 6, 10] {
        ledger.charge(path, bytes).unwrap();
        assert_eq!(ledger.peak, bytes);
    }
    assert_eq!(
        ledger.charge(path, 11),
        Err(super::Refusal::Memory {
            path: "source".into(),
            bytes: 11,
            budget: 10,
        })
    );
    assert_eq!(ledger.peak, 11);
    ledger.charge(path, 2).unwrap();
    assert_eq!(ledger.peak, 11);
}
