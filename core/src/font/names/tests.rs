use super::*;

fn table(records: &[[u16; 6]], strings: &[u8]) -> Vec<u8> {
    let start = 6 + 12 * records.len();
    let base = start.min(usize::from(u16::MAX));
    let mut table: Vec<u8> = [0, records.len() as u16, base as u16]
        .into_iter()
        .flat_map(u16::to_be_bytes)
        .collect();
    for [platform, encoding, language, id, length, offset] in records {
        let offset = offset + (start - base) as u16;
        for value in [*platform, *encoding, *language, *id, *length, offset] {
            table.extend(value.to_be_bytes());
        }
    }
    table.extend(strings);
    table
}

fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_be_bytes).collect()
}

#[test]
fn lookup_work_is_bounded_by_the_input() {
    for stride in [0, 2] {
        let steps = |count: u16| {
            let records: Vec<_> = (0..count)
                .map(|index| {
                    let offset = stride * index;
                    [3, 1, index, STYLE, 2 * count - offset, offset]
                })
                .collect();
            let table = table(&records, &utf16(&" ".repeat(count.into())));
            STEPS.with(|steps| steps.set(0));
            assert_eq!(name(&table, &[STYLE]), None);
            STEPS.with(|steps| steps.get())
        };
        let (small, large) = (steps(1000), steps(8000));
        assert!(
            small > 0 && large <= 9 * small,
            "{small} then {large} steps"
        );
    }
}

#[test]
fn an_english_name_is_found_behind_many_other_languages() {
    let mut strings = utf16(&" ".repeat(100));
    strings.extend(b"Bold");
    let mut records: Vec<_> = (0x0409..5000)
        .map(|language| [3, 1, language, STYLE, 200, 0])
        .collect();
    records.push([1, 0, MACINTOSH_ENGLISH, STYLE, 4, 200]);
    assert_eq!(
        name(&table(&records, &strings), &[TYPOGRAPHIC_STYLE, STYLE]).as_deref(),
        Some("Bold")
    );
}

#[test]
fn an_unsupported_encoding_does_not_hide_a_supported_one() {
    let records = [
        [3, 3, WINDOWS_US_ENGLISH, STYLE, 8, 0],
        [3, 1, WINDOWS_US_ENGLISH, STYLE, 8, 0],
    ];
    assert_eq!(
        name(&table(&records, &utf16("Bold")), &[STYLE]).as_deref(),
        Some("Bold")
    );
}

#[test]
fn a_long_name_is_cut_between_characters() {
    for text in [
        "\u{1F600}".repeat(5000),
        format!("a{}", "\u{1F600}".repeat(5000)),
    ] {
        let strings = utf16(&text);
        let records = [[3, 1, WINDOWS_US_ENGLISH, STYLE, strings.len() as u16, 0]];
        let expected: String = text.chars().take(MAX_NAME_CHARS).collect();
        assert_eq!(name(&table(&records, &strings), &[STYLE]), Some(expected));
    }
    let records = [[1, 0, MACINTOSH_ENGLISH, STYLE, 5000, 0]];
    assert_eq!(
        name(&table(&records, &[b'a'; 5000]), &[STYLE]),
        Some("a".repeat(MAX_NAME_CHARS))
    );
}
