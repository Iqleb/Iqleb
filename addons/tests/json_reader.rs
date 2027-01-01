use iqleb_addons::Json;

#[test]
fn numbers_keep_whether_they_were_written_whole() {
    let text = br#"{"a":1,"b":1.0,"c":-2,"d":1e2,"e":18446744073709551616}"#;
    let value = Json::parse(text).unwrap();
    let whole = |key| value.get(key).unwrap().whole();
    assert_eq!(whole("a"), Some(1));
    assert_eq!(whole("b"), None);
    assert_eq!(whole("c"), Some(-2));
    assert_eq!(whole("d"), None);
    assert_eq!(whole("e"), None);
    assert_eq!(value.get("b").unwrap().number(), Some(1.0));
    assert_eq!(value.get("a").unwrap().number(), Some(1.0));
}

#[test]
fn reasons_never_carry_control_characters_from_the_text() {
    for text in ["{\"a\":\u{7}}", "{\"\u{1b}[2J\":}", "\u{202e}"] {
        let reason = Json::parse(text.as_bytes()).unwrap_err();
        assert!(!reason.chars().any(char::is_control), "{reason:?}");
    }
}
