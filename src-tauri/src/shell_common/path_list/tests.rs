use super::{has_entry, with_entry, without_entry, MAX_UNITS};

const DIR: &str = r"C:\Users\Müller\AppData\Local\Iqleb";

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn added(list: &[u16]) -> Vec<u16> {
    with_entry(list, &units(DIR)).unwrap().unwrap()
}

#[test]
fn removing_the_added_entry_gives_back_the_same_list() {
    let long = (0..2_000)
        .map(|index| format!(r"C:\tools\{index}"))
        .collect::<Vec<_>>()
        .join(";");
    for list in [
        "",
        r"C:\a",
        r"C:\a;",
        r"C:\a;;%USERPROFILE%\bin; C:\b ;",
        r#""C:\with space";C:\ä"#,
        &long,
    ] {
        let list = units(list);
        let added = added(&list);
        assert!(has_entry(&added, &units(DIR)));
        assert_eq!(without_entry(&added, &units(DIR)), Some(list));
    }
}

#[test]
fn an_unpaired_surrogate_is_kept() {
    let mut list = units(r"C:\a");
    list.push(0xd800);
    assert_eq!(
        without_entry(&added(&list), &units(DIR)),
        Some(list.clone())
    );
}

#[test]
fn the_entry_goes_to_the_end() {
    assert_eq!(added(&units(r"C:\a")), units(&format!(r"C:\a;{DIR}")));
    assert_eq!(added(&units(r"C:\a;")), units(&format!(r"C:\a;{DIR};")));
    assert_eq!(added(&[]), units(DIR));
}

#[test]
fn an_entry_that_is_there_in_any_spelling_is_not_added_again() {
    for entry in [
        DIR.to_string(),
        DIR.to_uppercase(),
        format!(r"{DIR}\"),
        format!("\"{DIR}\""),
        format!(" {DIR} "),
    ] {
        let list = units(&format!(r"C:\a;{entry};C:\b"));
        assert_eq!(with_entry(&list, &units(DIR)), Ok(None), "{entry}");
        assert_eq!(
            without_entry(&list, &units(DIR)),
            Some(units(r"C:\a;C:\b")),
            "{entry}"
        );
    }
}

#[test]
fn only_the_whole_entry_counts() {
    let list = units(&format!(r"{DIR}\sub;{DIR}2;C:\x{DIR}"));
    assert!(!has_entry(&list, &units(DIR)));
    assert_eq!(without_entry(&list, &units(DIR)), None);
}

#[test]
fn a_list_at_the_windows_limit_is_accepted_and_one_past_it_is_refused() {
    let room = MAX_UNITS - 1 - units(DIR).len();
    let fits = vec![u16::from(b'a'); room];
    assert_eq!(added(&fits).len(), MAX_UNITS);
    let error = with_entry(&vec![u16::from(b'a'); room + 1], &units(DIR)).unwrap_err();
    assert!(error.contains("longer than 32766"), "{error}");
}

#[test]
fn a_folder_with_a_semicolon_is_refused() {
    let error = with_entry(&units(r"C:\a"), &units(r"C:\x;y")).unwrap_err();
    assert!(error.contains("semicolon"), "{error}");
}
