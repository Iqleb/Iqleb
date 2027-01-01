use super::{is_plain_iso639_2, iso639_2, parse_tag, ISO_639_1, MAX_LANGUAGE_TAG_BYTES};

#[test]
fn iso_639_1_table_is_strictly_sorted_and_ascii_lowercase() {
    for pair in ISO_639_1.windows(2) {
        assert!(pair[0].0 < pair[1].0, "{:?} >= {:?}", pair[0].0, pair[1].0);
    }
    for (alpha2, alpha3) in ISO_639_1 {
        assert!(alpha2.iter().all(u8::is_ascii_lowercase));
        assert!(alpha3.iter().all(u8::is_ascii_lowercase));
        assert_eq!(
            iso639_2(std::str::from_utf8(&alpha2).unwrap()),
            Some(alpha3)
        );
    }
}

#[test]
fn parse_tag_enforces_charset_subtags_und_and_length_bounds() {
    assert_eq!(parse_tag(b"fr-CA"), Some("fr-CA".to_string()));
    assert_eq!(parse_tag(b"fr-CA\0\0extra"), Some("fr-CA".to_string()));
    assert_eq!(parse_tag(b""), None);
    assert_eq!(parse_tag(b"\0fr"), None);
    assert_eq!(parse_tag(b"und"), None);
    assert_eq!(parse_tag(b"UND"), None);
    assert_eq!(parse_tag(b"fr\n"), None);
    assert_eq!(parse_tag(b"fr\xff"), None);
    assert_eq!(parse_tag(b"fr ca"), None);
    assert_eq!(parse_tag(b"-fr"), None);
    assert_eq!(parse_tag(b"fr-"), None);
    assert_eq!(parse_tag(b"fr--ca"), None);
    assert_eq!(parse_tag(b"-"), None);

    let at_limit = format!("fr-{}", "a".repeat(MAX_LANGUAGE_TAG_BYTES - 3));
    assert_eq!(at_limit.len(), MAX_LANGUAGE_TAG_BYTES);
    assert_eq!(parse_tag(at_limit.as_bytes()), Some(at_limit));

    let over_limit = format!("fr-{}", "a".repeat(MAX_LANGUAGE_TAG_BYTES - 2));
    assert_eq!(over_limit.len(), MAX_LANGUAGE_TAG_BYTES + 1);
    assert_eq!(parse_tag(over_limit.as_bytes()), None);
}

#[test]
fn is_plain_iso639_2_requires_exactly_three_lowercase_ascii_letters() {
    assert!(is_plain_iso639_2("fra"));
    assert!(is_plain_iso639_2("deu"));
    assert!(!is_plain_iso639_2("ar"));
    assert!(!is_plain_iso639_2("fr-CA"));
    assert!(!is_plain_iso639_2("FRA"));
    assert!(!is_plain_iso639_2("123"));
}

#[test]
fn iso639_2_maps_bcp47_aliases_grandfathered_and_rejects_invalid_inputs() {
    assert_eq!(iso639_2("FR-ca"), Some(*b"fra"));
    assert_eq!(iso639_2("zh-Hans-CN"), Some(*b"zho"));
    assert_eq!(iso639_2("iw"), Some(*b"heb"));
    assert_eq!(iso639_2("in-ID"), Some(*b"ind"));
    assert_eq!(iso639_2("ji"), Some(*b"yid"));
    assert_eq!(iso639_2("jw"), Some(*b"jav"));
    assert_eq!(iso639_2("mo"), Some(*b"ron"));
    assert_eq!(iso639_2("sh"), Some(*b"hbs"));
    assert_eq!(iso639_2("I-Klingon"), Some(*b"tlh"));
    assert_eq!(iso639_2("art-lojban"), Some(*b"jbo"));
    assert_eq!(iso639_2("no-bok"), Some(*b"nob"));
    assert_eq!(iso639_2("no-nyn"), Some(*b"nno"));
    assert_eq!(iso639_2("i-lux"), Some(*b"ltz"));
    assert_eq!(iso639_2("sgn-BE-FR"), Some(*b"sfb"));
    assert_eq!(iso639_2("YUE-hk"), Some(*b"yue"));
    assert_eq!(iso639_2("GSW"), Some(*b"gsw"));
    assert_eq!(iso639_2("zxx"), Some(*b"zxx"));
    assert_eq!(iso639_2("mul"), Some(*b"mul"));
    assert_eq!(iso639_2("fre-CA"), Some(*b"fre"));
    assert_eq!(iso639_2("en-GB-oed"), Some(*b"eng"));

    assert_eq!(iso639_2(""), None);
    assert_eq!(iso639_2("-fr"), None);
    assert_eq!(iso639_2("fr-"), None);
    assert_eq!(iso639_2("fr--ca"), None);
    assert_eq!(iso639_2("fr-CA!"), None);
    assert_eq!(iso639_2("fr ca"), None);
    assert_eq!(iso639_2("und"), None);
    assert_eq!(iso639_2("UND-Latn"), None);
    assert_eq!(iso639_2("x-custom"), None);
    assert_eq!(iso639_2("i-default"), None);
    assert_eq!(iso639_2("12"), None);
    assert_eq!(iso639_2("a1"), None);
    assert_eq!(iso639_2("123"), None);
    assert_eq!(iso639_2("ab1"), None);
    assert_eq!(iso639_2("abcd"), None);
    assert_eq!(iso639_2("zz"), None);
}
