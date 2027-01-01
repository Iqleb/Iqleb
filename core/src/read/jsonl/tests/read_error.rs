use super::super::arrow_stream::decode_error_field;

#[test]
fn decode_error_field_extracts_the_column_name() {
    let message = "Json error: whilst decoding field 'id': failed to parse \
                   \"past-the-sample\" as Int64";
    assert_eq!(decode_error_field(message).as_deref(), Some("id"));
}

#[test]
fn decode_error_field_ignores_unrelated_errors() {
    assert_eq!(decode_error_field("Json error: trailing comma"), None);
}
