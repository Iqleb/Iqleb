use crate::common::utf16::utf16;
use crate::input_encoding_edges::support::to_tsv;
use iqleb_core::{convert, ConvertOptions, InputEncoding, OutputFormat};

const SCRIPTS: [(&str, &str); 5] = [
    ("cyrillic", "\u{438}\u{43c}\u{44f},\u{433}\u{43e}\u{440}\u{43e}\u{434}\n\u{410}\u{43d}\u{43d}\u{430},\u{41c}\u{43e}\u{441}\u{43a}\u{432}\u{430}\n"),
    ("greek", "\u{3cc}\u{3bd}\u{3bf}\u{3bc}\u{3b1},\u{3c0}\u{3cc}\u{3bb}\u{3b7}\n\u{386}\u{3bd}\u{3bd}\u{3b1},\u{391}\u{3b8}\u{3ae}\u{3bd}\u{3b1}\n"),
    ("arabic", "\u{627}\u{633}\u{645},\u{645}\u{62f}\u{64a}\u{646}\u{629}\n\u{644}\u{64a}\u{644}\u{649},\u{62f}\u{645}\u{634}\u{642}\n"),
    ("hebrew", "\u{5e9}\u{5dd},\u{5e2}\u{5d9}\u{5e8}\n\u{5d3}\u{5e0}\u{5d4},\u{5d7}\u{5d9}\u{5e4}\u{5d4}\n"),
    ("dashes", "\u{438}\u{43c}\u{44f},\u{433}\u{43e}\u{440}\u{43e}\u{434}\n\u{410}\u{43d}\u{43d}\u{430} \u{2014} \u{44f},\u{41c}\u{43e}\u{441}\u{43a}\u{432}\u{430} \u{2116} 5\n"),
];

const ORDERS: [(InputEncoding, &str); 2] = [
    (InputEncoding::Utf16Le, "utf-16le"),
    (InputEncoding::Utf16Be, "utf-16be"),
];

fn table(text: &str) -> String {
    let (header, row) = text.split_once('\n').unwrap();
    format!("{header}\n{}", row.repeat(300))
}

fn with_tabs(text: &str) -> String {
    text.replace(',', "\t")
}

fn encoded(text: &str, order: InputEncoding) -> Vec<u8> {
    utf16(text, false, matches!(order, InputEncoding::Utf16Le))
}

#[test]
fn undeclared_utf16_text_of_other_scripts_is_refused_naming_the_input_encoding() {
    for (script, text) in SCRIPTS {
        for (order, token) in ORDERS {
            for text in [text.to_string(), table(text)] {
                let error = to_tsv("in.csv", encoded(&text, order), None).unwrap_err();
                assert!(
                    error
                        .to_string()
                        .contains(&format!("--input-encoding {token}")),
                    "{script} {token}: {error}"
                );
            }
        }
    }
}

#[test]
fn the_same_text_converts_when_declared_and_as_utf8() {
    for (script, text) in SCRIPTS {
        let text = table(text);
        for (order, token) in ORDERS {
            let out = to_tsv("in.csv", encoded(&text, order), Some(order)).unwrap();
            assert!(out == with_tabs(&text), "{script} {token}");
        }
        assert!(to_tsv("in.csv", text.as_bytes(), None).unwrap() == with_tabs(&text));
    }
}

#[test]
fn utf8_text_with_stray_nul_and_control_characters_still_converts() {
    for text in [
        "id,note\n1,a\0b\n2,ab\0c\n3,plain\n",
        "\u{438}\u{43c}\u{44f},b\n\u{410}\0\u{43d},1\n\u{43d}\0\u{43d},2\n",
        "a,b\n\u{1}\u{4}\u{1}\u{4},x\0\0\n",
        "a\u{1}b\u{1}c\n1\u{1}\0\u{1}3\n4\u{1}\0\u{1}6\n",
    ] {
        assert_eq!(
            to_tsv("in.csv", text.as_bytes(), None).unwrap(),
            with_tabs(text)
        );
    }
}

#[test]
fn indic_utf16_with_whitespace_tab_or_line_break_bytes_needs_an_encoding() {
    for text in [
        "नाम\nउदय\n",
        "नाम,शहर\nसीमा,दिल्ली\n",
        "नाम\nसीमा\nदिल्ली\n",
        "தமிழ்,நகரம்\nசென்னை,கோவை\n",
        "ഊ—നഗരം\nകേരളം\n",
        "പേര്\nഊഷ്മാവ്\n",
        "നഗരം\nകേരളം\nകൊല്ലം\n",
        "ഊട്ടി,ഊർജം\nനഗരം,കേരളം\n",
        "नाम\nउत्तर\nउदय",
        "नाम\r\nराम\r\n",
    ] {
        for (order, token) in ORDERS {
            let bytes = encoded(text, order);
            let error = to_tsv("in.csv", &bytes, None).unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains(&format!("--input-encoding {token}")),
                "{error}"
            );
            assert_eq!(
                to_tsv("in.csv", &bytes, Some(order)).unwrap(),
                format!("{}\n", with_tabs(text).trim_end().replace("\r\n", "\n"))
            );
        }
    }
}

#[test]
fn indic_utf16_tsv_with_an_empty_cell_needs_an_encoding() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tsv");
    let output = dir.path().join("out.csv");
    let mut options = ConvertOptions {
        to: OutputFormat::Csv,
        ..ConvertOptions::default()
    };
    for text in [
        "పేరు\tనగరం\tగమనిక\nసీత\tవరంగల్\t\nరాము\tగుంటూరు\tమంచి\n",
        "ନାମ\tସହର\tଟିପ୍ପଣୀ\nସୀତା\t\tଭଲ\nରାମ\tପୁରୀ\t\n",
        "ఉరు\tనగరం\nఉష\t\n",
    ] {
        for (order, token) in ORDERS {
            for text in [text, text.strip_suffix('\n').unwrap()] {
                std::fs::write(&input, encoded(text, order)).unwrap();
                options.csv.encoding = None;
                let error = convert(&input, &output, &options, |_| {}).unwrap_err();
                assert!(
                    error
                        .to_string()
                        .contains(&format!("--input-encoding {token}")),
                    "{text:?} {token}: {error}"
                );
                options.csv.encoding = Some(order);
                convert(&input, &output, &options, |_| {}).unwrap();
                assert_eq!(
                    std::fs::read_to_string(&output)
                        .unwrap()
                        .trim_end_matches('\n'),
                    text.trim_end_matches('\n').replace('\t', ",")
                );
                std::fs::remove_file(&output).unwrap();
            }
        }
    }
}

#[test]
fn a_nul_inside_a_tsv_cell_does_not_skip_the_utf16_check() {
    let error = to_tsv("in.csv", "\0y\t\u{1}\0\n\ty\n", None).unwrap_err();
    assert!(
        error.to_string().contains("--input-encoding utf-16be"),
        "{error}"
    );
}

#[test]
fn single_character_tsv_cells_are_not_utf16() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tsv");
    let output = dir.path().join("out.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..ConvertOptions::default()
    };
    for (tsv, csv) in [
        ("x\r\n\0\r\nx\r\n\0\r\n", "x\n\0\nx\n\0\n"),
        ("a\tb\tc\n1\t2\t3\n4\t5\t6\n", "a,b,c\n1,2,3\n4,5,6\n"),
        ("a\tb\r\nx\t\0b\r\n\0b\tx\r\n", "a,b\nx,\0b\n\0b,x\n"),
        ("a\tb\r\nx\té\r\n\0\t\0b\r\n", "a,b\nx,é\n\0,\0b\n"),
        ("a\tb\n1\té\n\0\t\0\n", "a,b\n1,é\n\0,\0\n"),
        ("a\tb\r\n\0\té\r\n\0\té\r\n", "a,b\n\0,é\n\0,é\n"),
        ("a\tb\n1\t1\né\t\0\n\0\té\n", "a,b\n1,1\né,\0\n\0,é\n"),
        ("a\tb\n\t\0\n\0\t\n", "a,b\n,\0\n\0,\n"),
        ("a\tb\r\n\0\t\0\r\n1\t1\r\n", "a,b\n\0,\0\n1,1\n"),
        ("\0\tab\na\tx\n\t\0\n", "\0,ab\na,x\n,\0\n"),
    ] {
        std::fs::write(&input, tsv).unwrap();
        convert(&input, &output, &options, |_| {}).unwrap();
        assert_eq!(std::fs::read_to_string(&output).unwrap(), csv);
    }
}

#[test]
fn tsv_probe_ending_between_cr_and_lf_keeps_nul_fields() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tsv");
    let output = dir.path().join("out.csv");
    let text = format!("a\tb\tccc\r\n{}", "\0\t\0\txx\r\n".repeat(200));
    assert_eq!(&text.as_bytes()[1023..1025], b"\r\n");
    std::fs::write(&input, text).unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..ConvertOptions::default()
    };
    convert(&input, &output, &options, |_| {}).unwrap();
    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        format!("a,b,ccc\n{}", "\0,\0,xx\n".repeat(200))
    );
}
