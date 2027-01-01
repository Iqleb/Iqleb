use iqleb_core::font::{inspect_font, read_font, FontFormat, FontLimits};

use super::support::fixture;

fn inspected(name: &str) -> iqleb_core::font::FontInspection {
    let (format, font) = read_font(&fixture(name), &FontLimits::default()).unwrap();
    inspect_font(format, &font)
}

#[test]
fn a_truetype_font_reports_its_names_and_glyphs() {
    let info = inspected("latin.ttf");
    assert_eq!(info.format, "ttf");
    assert_eq!(info.outlines, "TrueType");
    assert_eq!(info.family.as_deref(), Some("Iqleb Latin Test"));
    assert_eq!(info.style.as_deref(), Some("Regular"));
    assert!(info.license.unwrap().contains("CC0"));
    assert_eq!(info.glyph_count, Some(10));
    assert!(!info.variable);
    let tags: Vec<_> = info.tables.iter().map(|table| table.tag.as_str()).collect();
    assert!(tags.windows(2).all(|pair| pair[0] <= pair[1]));
    assert!(tags.contains(&"glyf") && tags.contains(&"cmap"));
}

#[test]
fn a_cff_font_and_a_variable_font_are_told_apart() {
    assert_eq!(inspected("cff.otf").outlines, "CFF");
    assert_eq!(inspected("cff.otf").format, "otf");
    let variable = inspected("variable.ttf");
    assert!(variable.variable);
    assert!(variable.tables.iter().any(|table| table.tag == "gvar"));
}

#[test]
fn a_wrapped_font_reports_the_wrapper_and_its_blocks() {
    let woff = inspected("metadata.woff");
    assert_eq!(woff.format, "woff");
    assert!(woff.metadata_bytes.unwrap() > 100);
    assert_eq!(woff.private_bytes, Some(21));
    let woff2 = inspected("metadata.woff2");
    assert_eq!(woff2.format, FontFormat::Woff2.name());
    assert_eq!(woff2.family, woff.family);
    assert_eq!(inspected("latin.ttf").metadata_bytes, None);
}

#[test]
fn arabic_and_cjk_fonts_report_their_glyph_counts() {
    assert_eq!(inspected("arabic.ttf").glyph_count, Some(35));
    assert_eq!(inspected("cjk.ttf").glyph_count, Some(332));
}

#[test]
fn a_collection_inspection_counts_its_members_and_describes_the_first() {
    let info = iqleb_core::inspect_collection(&super::support::fixture_path("mixed.ttc"))
        .unwrap()
        .font
        .unwrap();
    assert_eq!(info.members, Some(3));
    assert_eq!(info.outlines, "TrueType");
    let cff = iqleb_core::inspect_collection(&super::support::fixture_path("cff-pair.otc"))
        .unwrap()
        .font
        .unwrap();
    assert_eq!(cff.members, Some(2));
    assert_eq!(cff.outlines, "CFF");
}

fn named(records: &[(u16, u16, u16, &str)]) -> iqleb_core::font::FontInspection {
    let mut table = Vec::new();
    let mut strings: Vec<u8> = Vec::new();
    for value in [0, records.len() as u16, 6 + 12 * records.len() as u16] {
        table.extend(value.to_be_bytes());
    }
    for (platform, language, id, text) in records {
        let encoded: Vec<u8> = if *platform == 1 {
            text.as_bytes().to_vec()
        } else {
            text.encode_utf16().flat_map(u16::to_be_bytes).collect()
        };
        for value in [
            *platform,
            u16::from(*platform == 3),
            *language,
            *id,
            encoded.len() as u16,
            strings.len() as u16,
        ] {
            table.extend(value.to_be_bytes());
        }
        strings.extend(encoded);
    }
    table.extend(strings);
    let mut font = super::support::read_fixture("latin.ttf");
    let name = font.tables.iter_mut().find(|t| &t.tag == b"name").unwrap();
    name.data = table;
    inspect_font(FontFormat::Ttf, &font)
}

#[test]
fn windows_names_are_reported_in_english_before_any_other_language() {
    let info = named(&[
        (1, 0, 2, "Mac Bold"),
        (3, 0x0403, 2, "Negreta"),
        (3, 0x0403, 13, "Llicencia"),
        (3, 0x0406, 2, "fed"),
        (3, 0x0409, 2, "Bold"),
        (3, 0x0409, 13, "License"),
        (3, 0x040A, 2, "Negrita"),
    ]);
    assert_eq!(info.style.as_deref(), Some("Bold"));
    assert_eq!(info.license.as_deref(), Some("License"));
}

#[test]
fn macintosh_names_are_reported_in_english_before_any_other_language() {
    let info = named(&[(1, 2, 2, "Fett"), (1, 0, 2, "Bold")]);
    assert_eq!(info.style.as_deref(), Some("Bold"));
}

#[test]
fn a_font_without_an_english_name_reports_the_name_it_has() {
    let info = named(&[(3, 0x0403, 2, "Negreta")]);
    assert_eq!(info.style.as_deref(), Some("Negreta"));
}

#[test]
fn the_plain_inspection_of_a_collection_says_how_to_get_its_fonts() {
    let error =
        iqleb_core::inspect(&super::support::fixture_path("cjk-pair.ttc"), None).unwrap_err();
    match error {
        iqleb_core::IqlebError::FontRefused { refusal, message } => {
            assert_eq!(refusal, "font-collection");
            assert!(message.contains("--page all"), "{message}");
            assert!(!message.contains("extension"), "{message}");
        }
        other => panic!("{other}"),
    }
}
