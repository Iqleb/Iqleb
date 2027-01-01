use iqleb_core::font::{FontInspection, FontMemberInfo, MAX_MEMBER_FONTS};
use serde_json::json;

use super::support::{fixture, fixture_path};

const SOURCES: [&str; 4] = ["latin.ttf", "arabic.ttf", "cjk.ttf", "variable.ttf"];

fn collection_of(fonts: &[Vec<u8>]) -> Vec<u8> {
    let directory = |font: &[u8]| 12 + 16 * usize::from(u16::from_be_bytes([font[4], font[5]]));
    let mut out = b"ttcf".to_vec();
    out.extend(0x0001_0000_u32.to_be_bytes());
    out.extend((fonts.len() as u32).to_be_bytes());
    let mut at = 12 + 4 * fonts.len();
    for font in fonts {
        out.extend((at as u32).to_be_bytes());
        at += directory(font);
    }
    let mut bodies = Vec::new();
    for font in fonts {
        let mut head = font[..directory(font)].to_vec();
        let (records, _) = head[12..].as_chunks_mut::<16>();
        for record in records {
            let offset = u32::from_be_bytes(record[8..12].try_into().unwrap()) as usize;
            let length = u32::from_be_bytes(record[12..16].try_into().unwrap()) as usize;
            record[8..12].copy_from_slice(&((at + bodies.len()) as u32).to_be_bytes());
            bodies.extend(&font[offset..offset + length]);
            bodies.resize(bodies.len().next_multiple_of(4), 0);
        }
        out.extend(head);
    }
    assert_eq!(out.len(), at);
    out.extend(bodies);
    out
}

fn single(name: &str) -> FontMemberInfo {
    let font = iqleb_core::inspect(&fixture_path(name), None)
        .unwrap()
        .font
        .unwrap();
    FontMemberInfo {
        family: font.family,
        style: font.style,
        outlines: font.outlines,
        glyph_count: font.glyph_count,
    }
}

fn inspected(dir: &std::path::Path, count: usize) -> FontInspection {
    let fonts: Vec<Vec<u8>> = (0..count)
        .map(|index| fixture(SOURCES[index % SOURCES.len()]))
        .collect();
    let path = dir.join(format!("{count}.ttc"));
    std::fs::write(&path, collection_of(&fonts)).unwrap();
    iqleb_core::inspect_collection(&path).unwrap().font.unwrap()
}

#[test]
fn a_four_font_collection_reports_its_members_in_file_order() {
    let dir = tempfile::tempdir().unwrap();
    let font = inspected(dir.path(), 4);
    assert_eq!(font.members, Some(4));
    let expected: Vec<FontMemberInfo> = SOURCES.into_iter().map(single).collect();
    assert_eq!(font.member_fonts, expected);
    let families: Vec<_> = expected
        .iter()
        .map(|member| member.family.clone())
        .collect();
    assert!(families.iter().all(Option::is_some));
    assert_ne!(families[0], families[1]);
    assert_ne!(expected[1].glyph_count, expected[2].glyph_count);
    let json = serde_json::to_value(&font).unwrap();
    assert_eq!(json["memberFonts"].as_array().unwrap().len(), 4);
    assert_eq!(json["memberFonts"][1]["glyphCount"], 35);
    assert_eq!(json["memberFonts"][1]["outlines"], "TrueType");
    assert_eq!(json["memberFonts"][1]["family"], json!(families[1]));
}

#[test]
fn a_long_collection_reports_its_first_members_and_the_whole_count() {
    let dir = tempfile::tempdir().unwrap();
    let font = inspected(dir.path(), 40);
    assert_eq!(MAX_MEMBER_FONTS, 32);
    assert_eq!(font.members, Some(40));
    assert_eq!(font.member_fonts.len(), 32);
    assert_eq!(font.member_fonts[31], single(SOURCES[31 % 4]));
}

#[test]
fn the_shipped_collections_report_every_member() {
    for (name, outlines) in [
        ("cjk-pair.ttc", vec!["TrueType", "TrueType"]),
        ("cff-pair.otc", vec!["CFF", "CFF"]),
        ("mixed.ttc", vec!["TrueType", "TrueType", "CFF"]),
    ] {
        let font = iqleb_core::inspect_collection(&fixture_path(name))
            .unwrap()
            .font
            .unwrap();
        let found: Vec<&str> = font
            .member_fonts
            .iter()
            .map(|member| member.outlines)
            .collect();
        assert_eq!(found, outlines, "{name}");
        assert_eq!(font.members, Some(found.len() as u32), "{name}");
    }
}

#[test]
fn a_single_font_has_no_member_list() {
    for name in ["latin.ttf", "cff.otf", "metadata.woff", "metadata.woff2"] {
        let info = iqleb_core::inspect(&fixture_path(name), None).unwrap();
        assert!(
            info.font.as_ref().unwrap().member_fonts.is_empty(),
            "{name}"
        );
        let json = serde_json::to_value(&info).unwrap();
        assert!(json["font"].get("memberFonts").is_none(), "{name}");
        assert!(json["font"].get("members").is_none(), "{name}");
        assert!(json.get("model").is_none(), "{name}");
    }
}
