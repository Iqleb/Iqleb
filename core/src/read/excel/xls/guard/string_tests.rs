use super::strings::{label_bytes, string_bytes};

fn sst(entries: &[Vec<u8>]) -> Vec<u8> {
    let mut data = vec![0; 8];
    data.extend(entries.iter().flatten());
    data
}

fn entry(characters: u16, flags: u8, rest: &[u8], payload: &[u8]) -> Vec<u8> {
    let mut bytes = characters.to_le_bytes().to_vec();
    bytes.push(flags);
    bytes.extend(rest);
    bytes.extend(payload);
    bytes
}

fn ascii(count: usize) -> Vec<u8> {
    vec![b'x'; count]
}

fn wide_ascii(count: usize) -> Vec<u8> {
    [b'x', 0].repeat(count)
}

#[test]
fn compressed_and_wide_ascii_strings_are_one_byte_per_character() {
    let segments = vec![sst(&[
        entry(5, 0, &[], &ascii(5)),
        entry(3, 1, &[], &wide_ascii(3)),
    ])];
    assert_eq!(string_bytes(&segments, &mut None), Some(vec![5, 3]));
}

#[test]
fn a_latin_one_character_above_ascii_takes_two_bytes() {
    let segments = vec![sst(&[entry(4, 0, &[], &[b'a', 0xE9, 0xFF, b'b'])])];
    assert_eq!(string_bytes(&segments, &mut None), Some(vec![6]));
}

#[test]
fn wide_characters_take_their_utf8_length() {
    let units: Vec<u8> = [0x0041u16, 0x00E9, 0x4E2D, 0xD83D, 0xDE00]
        .into_iter()
        .flat_map(u16::to_le_bytes)
        .collect();
    let segments = vec![sst(&[entry(5, 1, &[], &units)])];
    assert_eq!(
        string_bytes(&segments, &mut None),
        Some(vec![1 + 2 + 3 + 4])
    );
}

#[test]
fn rich_text_runs_and_extensions_are_skipped() {
    let mut rich = entry(2, 0x8, &[1, 0], &ascii(2));
    rich.extend([0; 4]);
    let mut phonetic = entry(4, 0x4, &[3, 0, 0, 0], &ascii(4));
    phonetic.extend([0; 3]);
    let segments = vec![sst(&[rich, phonetic, entry(1, 0, &[], &ascii(1))])];
    assert_eq!(string_bytes(&segments, &mut None), Some(vec![2, 4, 1]));
}

#[test]
fn a_string_continued_in_the_next_record_is_one_string() {
    let first = sst(&[entry(10, 0, &[], &ascii(4))]);
    let mut second = vec![0];
    second.extend(ascii(6));
    second.extend(entry(2, 0, &[], &ascii(2)));
    assert_eq!(string_bytes(&[first, second], &mut None), Some(vec![10, 2]));
}

#[test]
fn a_continuation_may_change_the_character_width() {
    let first = sst(&[entry(6, 0, &[], &[0xE9, 0xE9])]);
    let mut second = vec![1];
    second.extend(wide_ascii(4));
    assert_eq!(string_bytes(&[first, second], &mut None), Some(vec![4 + 4]));
}

#[test]
fn an_empty_string_has_no_bytes() {
    let segments = vec![sst(&[entry(0, 0, &[], &[]), entry(1, 0, &[], &ascii(1))])];
    assert_eq!(string_bytes(&segments, &mut None), Some(vec![0, 1]));
}

#[test]
fn a_truncated_table_is_not_measured() {
    assert_eq!(string_bytes(&[vec![0; 4]], &mut None), None);
    assert_eq!(string_bytes(&[sst(&[vec![9, 0]])], &mut None), None);
    assert_eq!(
        string_bytes(&[sst(&[entry(9, 0, &[], &ascii(3))])], &mut None),
        None
    );
}

#[test]
fn a_label_is_charged_the_length_of_the_string_it_names() {
    let lengths = [7, 11, 13];
    let body = |index: u32| {
        let mut body = vec![0; 6];
        body.extend(index.to_le_bytes());
        body
    };
    assert_eq!(label_bytes(&body(0), &lengths), 7);
    assert_eq!(label_bytes(&body(2), &lengths), 13);
    assert_eq!(label_bytes(&body(3), &lengths), 0);
    assert_eq!(label_bytes(&[0; 4], &lengths), 0);
}

#[test]
fn the_first_byte_above_ascii_takes_two_bytes() {
    let segments = vec![sst(&[entry(2, 0, &[], &[0x7F, 0x80])])];
    assert_eq!(string_bytes(&segments, &mut None), Some(vec![3]));
}

#[test]
fn an_unpaired_surrogate_takes_the_three_bytes_of_its_replacement_character() {
    let units =
        |text: &[u16]| -> Vec<u8> { text.iter().flat_map(|unit| unit.to_le_bytes()).collect() };
    let cases: [(&[u16], u64); 4] = [
        (&[0xD800], 3),
        (&[0xDC00], 3),
        (&[0xDC00, 0xD800], 6),
        (&[0xD800, 0x41], 4),
    ];
    for (text, bytes) in cases {
        let segments = vec![sst(&[entry(text.len() as u16, 1, &[], &units(text))])];
        assert_eq!(
            string_bytes(&segments, &mut None),
            Some(vec![bytes]),
            "{text:x?}"
        );
    }
}
