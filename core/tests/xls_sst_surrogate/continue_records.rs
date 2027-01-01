use super::support::*;

#[test]
fn a_pair_cut_between_its_halves_by_a_continue_record_reads_whole() {
    let entries: Vec<Entry> = ["😀x", "a🎉b🚀c", "𠮷𠮷𠮷𠮷", "日本👍"]
        .into_iter()
        .map(plain)
        .collect();
    assert_round_trip(&entries, 24..60);
}

#[test]
fn strings_crossing_two_and_three_continue_records_read_whole() {
    let long: String = "😀é".repeat(40);
    let entries = vec![plain(&long), plain("abc😀"), plain(&"𝔘".repeat(70))];
    assert_round_trip(&entries, 14..64);
}

#[test]
fn formatting_runs_and_phonetic_data_around_a_cut_pair_do_not_disturb_the_text() {
    let entries = vec![
        Entry {
            units: "x🎉y🎉".encode_utf16().collect(),
            runs: 3,
            extension: 9,
        },
        Entry {
            units: "🚀🚀🚀".encode_utf16().collect(),
            runs: 2,
            extension: 30,
        },
        plain("tail😀"),
    ];
    assert_round_trip(&entries, 18..60);
}

#[test]
fn latin_text_that_switches_to_utf16_at_the_continuation_reads_whole() {
    let mixed: String = format!("{}😀{}𠮷", "a".repeat(30), "é".repeat(5));
    let entries = vec![plain(&mixed), plain(""), plain("plain")];
    assert_round_trip(&entries, 16..70);
}

#[test]
fn thirty_two_thousand_character_strings_read_whole() {
    let long: String = "😀".repeat(16383) + "z";
    let entries = vec![plain(&long), plain("𠮷")];
    assert_round_trip(&entries, 8224..8225);
}

#[test]
fn utf16_text_reads_whole_whatever_the_code_page_record_says() {
    let entries = vec![plain("café"), plain("Привет"), plain("中文"), plain("😀x")];
    let expected: Vec<String> = ["café", "Привет", "中文", "😀x"]
        .into_iter()
        .map(String::from)
        .collect();
    for codepage in [1200, 1252, 936, 1251, 437, 32768, 32769, 65001] {
        assert_eq!(
            read_back(&entries, 8224, Some(codepage)),
            expected,
            "code page {codepage}"
        );
    }
}
