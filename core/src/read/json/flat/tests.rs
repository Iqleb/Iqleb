use super::*;

#[derive(Default)]
struct Seen {
    names: Names,
    keys: Vec<String>,
    values: Vec<(usize, String)>,
}

impl Seen {
    fn knowing(names: &[&str]) -> Self {
        let mut seen = Self::default();
        for name in names {
            seen.names.push(name);
            seen.keys.push(name.to_string());
        }
        seen
    }
}

impl Members for Seen {
    fn names(&self) -> &Names {
        &self.names
    }

    fn column(&mut self, key: &str) -> Option<usize> {
        self.keys.iter().position(|known| known == key)
    }

    fn value(&mut self, column: usize, value: Flat) -> Option<()> {
        self.values.push((column, format!("{value:?}")));
        Some(())
    }
}

fn read(text: &str) -> Option<Vec<(usize, String)>> {
    let mut seen = Seen::knowing(&["a", "b", "c", "d", "e", "f", "g"]);
    let mut scanner = Scanner::new(text);
    scanner.record(&mut seen)?;
    scanner.at_end().then_some(seen.values)
}

fn value(text: &str) -> Option<String> {
    let mut read = read(&format!(r#"{{"a":{text}}}"#))?;
    assert_eq!(read.len(), 1, "{text}");
    Some(read.remove(0).1)
}

#[test]
fn members_are_found_in_any_order_and_spacing() {
    let columns = |text: &str| -> Vec<usize> {
        read(text)
            .unwrap_or_else(|| panic!("{text} is a flat record"))
            .iter()
            .map(|(column, _)| *column)
            .collect()
    };
    assert_eq!(columns(r#"{"a":1,"b":2,"c":3}"#), [0, 1, 2]);
    assert_eq!(columns(r#"{"g":1,"a":2,"f":3,"b":4}"#), [6, 0, 5, 1]);
    assert_eq!(columns(" { \"a\" :\t1 ,\r\n\"d\" : 2 } "), [0, 3]);
    assert!(columns("{ }").is_empty());
}

#[test]
fn a_record_outside_the_flat_subset_is_left_to_the_reference_parser() {
    for text in [
        "",
        "{",
        "[]",
        "{,}",
        r#"{"a"}"#,
        r#"{"a":}"#,
        r#"{"a":1,}"#,
        r#"{"a":1 "b":2}"#,
        r#"{"a":1,,"b":2}"#,
        r#"{"a" 1}"#,
        r#"{a:1}"#,
        r#"{"a":1}}"#,
        r#"{"a":1"#,
        r#"{"a":[1]}"#,
        r#"{"a":{"b":1}}"#,
        r#"{"\u0061":1}"#,
        r#"{"zz":1}"#,
        r#"{"a":"x}"#,
        "{\"a\":\"x\ny\"}",
        "{\"a\":\"x\u{1f}\"}",
        r#"{"a":"\"#,
        r#"{"a":nul}"#,
        r#"{"a":nullx}"#,
        r#"{"a":True}"#,
        r#"{"a":NaN}"#,
    ] {
        assert_eq!(read(text), None, "{text}");
    }
}

#[test]
fn a_name_that_needs_escaping_never_matches_its_unescaped_bytes() {
    let mut seen = Seen::knowing(&["a\"b", "c\\d", "e\nf"]);
    for text in ["{\"a\"b\":1}", "{\"c\\d\":1}", "{\"e\nf\":1}"] {
        assert_eq!(Scanner::new(text).record(&mut seen), None, "{text}");
    }
    assert_eq!(seen.names.len(), 3);
}

#[test]
fn numbers_follow_the_json_grammar() {
    for text in [
        "01", "-", "-01", "1.", ".5", "+1", "1e", "1e+", "1.e5", "--1", "1.2.3", "0x1", "00.5",
    ] {
        assert_eq!(value(text), None, "{text}");
    }
    for (text, expected) in [
        ("0", "Integer(0)"),
        ("-7", "Integer(-7)"),
        ("999999999999999999", "Integer(999999999999999999)"),
        ("1000000000000000000", "Other"),
        ("-0", "Other"),
        ("1e5", "Other"),
        ("1.5E-3", "Other"),
        (
            "1.25",
            "Decimal { mantissa: 125, scale: 2, negative: false }",
        ),
        ("-0.0", "Decimal { mantissa: 0, scale: 1, negative: true }"),
        ("0.1234567890123456789", "Other"),
    ] {
        assert_eq!(
            value(text).as_deref(),
            Some(format!("Number({text:?}, {expected})").as_str()),
            "{text}"
        );
    }
}

#[test]
fn a_float_is_the_nearest_double_to_its_literal() {
    let literals = [
        "0.1",
        "-0.0",
        "-0",
        "0.3",
        "2.675",
        "1234567.891",
        "9007199254740991.5",
        "9007199254740992",
        "9007199254740993",
        "900719925474099.3",
        "0.000000000000000001",
        "123456789012345.678",
        "1e300",
        "5e-324",
        "99999.99",
        "0.0001",
        "999999999999999999",
    ];
    for literal in literals {
        let text = format!(r#"{{"a":{literal}}}"#);
        let mut scanner = Scanner::new(&text);
        scanner.at = 5;
        let Some(Flat::Number(source, number)) = scanner.scalar() else {
            panic!("{literal} is a number");
        };
        let expected: f64 = literal.parse().unwrap();
        let actual = number.to_f64(source).unwrap();
        assert_eq!(actual.to_bits(), expected.to_bits(), "{literal}");
    }
    assert_eq!(Number::Other.to_f64("1e999"), None);
}

#[test]
fn plain_text_ends_at_the_first_byte_that_needs_attention() {
    for lead in 0..20 {
        for stop in [b'"', b'\\', 0, 0x1f, b'\n'] {
            for tail in 0..10 {
                let mut bytes = "é!#[]~\u{7f}xyz 0123456789".as_bytes()[..lead].to_vec();
                bytes.push(stop);
                bytes.resize(bytes.len() + tail, b'"');
                assert_eq!(plain_len(&bytes), lead, "{bytes:?}");
            }
        }
    }
    assert_eq!(plain_len(b"\x20\x21\x23\x5b\x5d\x7f\x80\xff\x20"), 9);
}

#[test]
fn a_string_keeps_its_quotes_only_when_it_holds_an_escape() {
    assert_eq!(value(r#""x é""#).as_deref(), Some(r#"Text("x é")"#));
    let mut scanner = Scanner::new(r#""a\"b\\" "#);
    assert_eq!(scanner.scalar(), Some(Flat::Escaped(r#""a\"b\\""#)));
}
