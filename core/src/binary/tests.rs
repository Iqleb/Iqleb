use super::*;
use arrow::datatypes::Field;

#[test]
fn tagged_base64_matches_rfc_4648_vectors() {
    for (raw, expected) in [
        (b"".as_slice(), "base64:"),
        (b"f".as_slice(), "base64:Zg=="),
        (b"fo".as_slice(), "base64:Zm8="),
        (b"foo".as_slice(), "base64:Zm9v"),
        (b"foob".as_slice(), "base64:Zm9vYg=="),
        (b"fooba".as_slice(), "base64:Zm9vYmE="),
        (b"foobar".as_slice(), "base64:Zm9vYmFy"),
        (&[0x00, 0xff, 0x61], "base64:AP9h"),
    ] {
        assert_eq!(encode(raw), expected);
    }
}

#[test]
fn mixed_text_escapes_only_reserved_prefixes() {
    assert_eq!(escape_mixed_text("plain"), "plain");
    assert_eq!(escape_mixed_text("base64:AP8="), "text:base64:AP8=");
    assert_eq!(escape_mixed_text("text:value"), "text:text:value");
}

#[test]
fn binary_null_and_empty_are_distinct() {
    let array = BinaryArray::from(vec![None, Some(b"".as_slice()), Some(&[0x00, 0xff])]);
    assert_eq!(encoded_value(&array, 0), None);
    assert_eq!(encoded_value(&array, 1).as_deref(), Some("base64:"));
    assert_eq!(encoded_value(&array, 2).as_deref(), Some("base64:AP8="));
    assert!(array.is_null(0));
    assert!(!array.is_null(1));
}

#[test]
fn text_batch_error_preserves_source_path() {
    let path = Path::new("fixture.csv");
    let schema = Arc::new(Schema::new(vec![Field::new("a", DataType::Utf8, true)]));
    let batch = RecordBatch::try_from_iter(vec![
        (
            "a",
            Arc::new(BinaryArray::from(vec![Some(b"a".as_slice())])) as ArrayRef,
        ),
        (
            "b",
            Arc::new(BinaryArray::from(vec![Some(b"b".as_slice())])) as ArrayRef,
        ),
    ])
    .unwrap();
    let err = text_batch(path, &schema, batch).unwrap_err();

    match &err {
        IqlebError::ReadFailed { path: err_path, .. } => {
            assert_eq!(err_path, &path.display().to_string());
            assert!(err.to_string().contains(&path.display().to_string()));
        }
        other => panic!("expected ReadFailed, got {other:?}"),
    }
}

#[test]
fn base64_decode_matches_rfc_4648_vectors() {
    for (raw, text) in [
        (b"".as_slice(), ""),
        (b"f".as_slice(), "Zg=="),
        (b"fo".as_slice(), "Zm8="),
        (b"foo".as_slice(), "Zm9v"),
        (b"foob".as_slice(), "Zm9vYg=="),
        (b"fooba".as_slice(), "Zm9vYmE="),
        (b"foobar".as_slice(), "Zm9vYmFy"),
        (&[0x00, 0xff, 0x61], "AP9h"),
        (&[0xfb, 0xff], "+/8="),
    ] {
        assert_eq!(decode(text).as_deref(), Some(raw));
    }
}

#[test]
fn base64_decode_round_trips_encode_for_every_length() {
    let bytes: Vec<u8> = (0..=255u8).cycle().take(1000).collect();
    for len in 0..=bytes.len() {
        let encoded = encode(&bytes[..len]);
        let text = encoded.strip_prefix(BASE64_PREFIX).unwrap();
        assert_eq!(decode(text).as_deref(), Some(&bytes[..len]));
    }
}

#[test]
fn base64_decode_rejects_invalid_input() {
    for text in [
        "Zg", "Zg=", "Z===", "====", "Zg==Zg==", "Zh==", "Zm9=", "Zm9v
", "Zm 9", "Zm9-", "Zg=a",
        "é===",
    ] {
        assert_eq!(decode(text), None, "{text:?}");
    }
}
