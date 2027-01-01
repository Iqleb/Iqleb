use crate::common;

use iqleb_core::rich_content::{
    read_markdown, read_pdf, DocumentBlock, DocumentPageContent, PageElementContent, TextDirection,
};
use iqleb_formats::OutputFormat;

const RIGHT_TO_LEFT_RANGES: [(u32, u32); 132] = [
    (0x05BE, 0x05BE),
    (0x05C0, 0x05C0),
    (0x05C3, 0x05C3),
    (0x05C6, 0x05C6),
    (0x05D0, 0x05EA),
    (0x05EF, 0x05F4),
    (0x0608, 0x0608),
    (0x060B, 0x060B),
    (0x060D, 0x060D),
    (0x061B, 0x064A),
    (0x066D, 0x066F),
    (0x0671, 0x06D5),
    (0x06E5, 0x06E6),
    (0x06EE, 0x06EF),
    (0x06FA, 0x070D),
    (0x070F, 0x0710),
    (0x0712, 0x072F),
    (0x074D, 0x07A5),
    (0x07B1, 0x07B1),
    (0x07C0, 0x07EA),
    (0x07F4, 0x07F5),
    (0x07FA, 0x07FA),
    (0x07FE, 0x0815),
    (0x081A, 0x081A),
    (0x0824, 0x0824),
    (0x0828, 0x0828),
    (0x0830, 0x083E),
    (0x0840, 0x0858),
    (0x085E, 0x085E),
    (0x0860, 0x086A),
    (0x0870, 0x088E),
    (0x08A0, 0x08C9),
    (0x200F, 0x200F),
    (0xFB1D, 0xFB1D),
    (0xFB1F, 0xFB28),
    (0xFB2A, 0xFB36),
    (0xFB38, 0xFB3C),
    (0xFB3E, 0xFB3E),
    (0xFB40, 0xFB41),
    (0xFB43, 0xFB44),
    (0xFB46, 0xFBC2),
    (0xFBD3, 0xFD3D),
    (0xFD50, 0xFD8F),
    (0xFD92, 0xFDC7),
    (0xFDF0, 0xFDFC),
    (0xFE70, 0xFE74),
    (0xFE76, 0xFEFC),
    (0x10800, 0x10805),
    (0x10808, 0x10808),
    (0x1080A, 0x10835),
    (0x10837, 0x10838),
    (0x1083C, 0x1083C),
    (0x1083F, 0x10855),
    (0x10857, 0x1089E),
    (0x108A7, 0x108AF),
    (0x108E0, 0x108F2),
    (0x108F4, 0x108F5),
    (0x108FB, 0x1091B),
    (0x10920, 0x10939),
    (0x1093F, 0x1093F),
    (0x10980, 0x109B7),
    (0x109BC, 0x109CF),
    (0x109D2, 0x10A00),
    (0x10A10, 0x10A13),
    (0x10A15, 0x10A17),
    (0x10A19, 0x10A35),
    (0x10A40, 0x10A48),
    (0x10A50, 0x10A58),
    (0x10A60, 0x10A9F),
    (0x10AC0, 0x10AE4),
    (0x10AEB, 0x10AF6),
    (0x10B00, 0x10B35),
    (0x10B40, 0x10B55),
    (0x10B58, 0x10B72),
    (0x10B78, 0x10B91),
    (0x10B99, 0x10B9C),
    (0x10BA9, 0x10BAF),
    (0x10C00, 0x10C48),
    (0x10C80, 0x10CB2),
    (0x10CC0, 0x10CF2),
    (0x10CFA, 0x10D23),
    (0x10E80, 0x10EA9),
    (0x10EAD, 0x10EAD),
    (0x10EB0, 0x10EB1),
    (0x10F00, 0x10F27),
    (0x10F30, 0x10F45),
    (0x10F51, 0x10F59),
    (0x10F70, 0x10F81),
    (0x10F86, 0x10F89),
    (0x10FB0, 0x10FCB),
    (0x10FE0, 0x10FF6),
    (0x1E800, 0x1E8C4),
    (0x1E8C7, 0x1E8CF),
    (0x1E900, 0x1E943),
    (0x1E94B, 0x1E94B),
    (0x1E950, 0x1E959),
    (0x1E95E, 0x1E95F),
    (0x1EC71, 0x1ECB4),
    (0x1ED01, 0x1ED3D),
    (0x1EE00, 0x1EE03),
    (0x1EE05, 0x1EE1F),
    (0x1EE21, 0x1EE22),
    (0x1EE24, 0x1EE24),
    (0x1EE27, 0x1EE27),
    (0x1EE29, 0x1EE32),
    (0x1EE34, 0x1EE37),
    (0x1EE39, 0x1EE39),
    (0x1EE3B, 0x1EE3B),
    (0x1EE42, 0x1EE42),
    (0x1EE47, 0x1EE47),
    (0x1EE49, 0x1EE49),
    (0x1EE4B, 0x1EE4B),
    (0x1EE4D, 0x1EE4F),
    (0x1EE51, 0x1EE52),
    (0x1EE54, 0x1EE54),
    (0x1EE57, 0x1EE57),
    (0x1EE59, 0x1EE59),
    (0x1EE5B, 0x1EE5B),
    (0x1EE5D, 0x1EE5D),
    (0x1EE5F, 0x1EE5F),
    (0x1EE61, 0x1EE62),
    (0x1EE64, 0x1EE64),
    (0x1EE67, 0x1EE6A),
    (0x1EE6C, 0x1EE72),
    (0x1EE74, 0x1EE77),
    (0x1EE79, 0x1EE7C),
    (0x1EE7E, 0x1EE7E),
    (0x1EE80, 0x1EE89),
    (0x1EE8B, 0x1EE9B),
    (0x1EEA1, 0x1EEA3),
    (0x1EEA5, 0x1EEA9),
    (0x1EEAB, 0x1EEBB),
];

const UNASSIGNED_IN_RIGHT_TO_LEFT_BLOCKS: [(u32, u32); 113] = [
    (0x0590, 0x0590),
    (0x05C8, 0x05CF),
    (0x05EB, 0x05EE),
    (0x05F5, 0x05FF),
    (0x070E, 0x070E),
    (0x074B, 0x074C),
    (0x07B2, 0x07BF),
    (0x07FB, 0x07FC),
    (0x082E, 0x082F),
    (0x083F, 0x083F),
    (0x085C, 0x085D),
    (0x085F, 0x085F),
    (0x086B, 0x086F),
    (0x088F, 0x088F),
    (0x0892, 0x0897),
    (0xFB37, 0xFB37),
    (0xFB3D, 0xFB3D),
    (0xFB3F, 0xFB3F),
    (0xFB42, 0xFB42),
    (0xFB45, 0xFB45),
    (0xFBC3, 0xFBD2),
    (0xFD90, 0xFD91),
    (0xFDC8, 0xFDCE),
    (0xFDD0, 0xFDEF),
    (0xFE75, 0xFE75),
    (0xFEFD, 0xFEFE),
    (0x10806, 0x10807),
    (0x10809, 0x10809),
    (0x10836, 0x10836),
    (0x10839, 0x1083B),
    (0x1083D, 0x1083E),
    (0x10856, 0x10856),
    (0x1089F, 0x108A6),
    (0x108B0, 0x108DF),
    (0x108F3, 0x108F3),
    (0x108F6, 0x108FA),
    (0x1091C, 0x1091E),
    (0x1093A, 0x1093E),
    (0x10940, 0x1097F),
    (0x109B8, 0x109BB),
    (0x109D0, 0x109D1),
    (0x10A04, 0x10A04),
    (0x10A07, 0x10A0B),
    (0x10A14, 0x10A14),
    (0x10A18, 0x10A18),
    (0x10A36, 0x10A37),
    (0x10A3B, 0x10A3E),
    (0x10A49, 0x10A4F),
    (0x10A59, 0x10A5F),
    (0x10AA0, 0x10ABF),
    (0x10AE7, 0x10AEA),
    (0x10AF7, 0x10AFF),
    (0x10B36, 0x10B38),
    (0x10B56, 0x10B57),
    (0x10B73, 0x10B77),
    (0x10B92, 0x10B98),
    (0x10B9D, 0x10BA8),
    (0x10BB0, 0x10BFF),
    (0x10C49, 0x10C7F),
    (0x10CB3, 0x10CBF),
    (0x10CF3, 0x10CF9),
    (0x10D28, 0x10D2F),
    (0x10D3A, 0x10E5F),
    (0x10E7F, 0x10E7F),
    (0x10EAA, 0x10EAA),
    (0x10EAE, 0x10EAF),
    (0x10EB2, 0x10EFC),
    (0x10F28, 0x10F2F),
    (0x10F5A, 0x10F6F),
    (0x10F8A, 0x10FAF),
    (0x10FCC, 0x10FDF),
    (0x10FF7, 0x10FFF),
    (0x1E8C5, 0x1E8C6),
    (0x1E8D7, 0x1E8FF),
    (0x1E94C, 0x1E94F),
    (0x1E95A, 0x1E95D),
    (0x1E960, 0x1EC70),
    (0x1ECB5, 0x1ED00),
    (0x1ED3E, 0x1EDFF),
    (0x1EE04, 0x1EE04),
    (0x1EE20, 0x1EE20),
    (0x1EE23, 0x1EE23),
    (0x1EE25, 0x1EE26),
    (0x1EE28, 0x1EE28),
    (0x1EE33, 0x1EE33),
    (0x1EE38, 0x1EE38),
    (0x1EE3A, 0x1EE3A),
    (0x1EE3C, 0x1EE41),
    (0x1EE43, 0x1EE46),
    (0x1EE48, 0x1EE48),
    (0x1EE4A, 0x1EE4A),
    (0x1EE4C, 0x1EE4C),
    (0x1EE50, 0x1EE50),
    (0x1EE53, 0x1EE53),
    (0x1EE55, 0x1EE56),
    (0x1EE58, 0x1EE58),
    (0x1EE5A, 0x1EE5A),
    (0x1EE5C, 0x1EE5C),
    (0x1EE5E, 0x1EE5E),
    (0x1EE60, 0x1EE60),
    (0x1EE63, 0x1EE63),
    (0x1EE65, 0x1EE66),
    (0x1EE6B, 0x1EE6B),
    (0x1EE73, 0x1EE73),
    (0x1EE78, 0x1EE78),
    (0x1EE7D, 0x1EE7D),
    (0x1EE7F, 0x1EE7F),
    (0x1EE8A, 0x1EE8A),
    (0x1EE9C, 0x1EEA0),
    (0x1EEA4, 0x1EEA4),
    (0x1EEAA, 0x1EEAA),
    (0x1EEBC, 0x1EEEF),
    (0x1EEF2, 0x1EFFF),
];

const RLM: &str = "\u{200f}";
const LRM: &str = "\u{200e}";
const ALM: &str = "\u{61c}";
const ADLAM: &str = "\u{1e900}\u{1e901}";
const HANIFI_ROHINGYA: &str = "\u{10d00}\u{10d01}";
const OLD_HUNGARIAN: &str = "\u{10c80}\u{10c81}";
const PHOENICIAN: &str = "\u{10900}\u{10901}";
const MENDE_KIKAKUI: &str = "\u{1e800}\u{1e801}";
const IMPERIAL_ARAMAIC: &str = "\u{10840}\u{10841}";
const HEBREW: &str = "\u{5d0}\u{5d1}";
const ARABIC: &str = "\u{627}\u{628}";

fn oracle_is_unassigned_in_right_to_left_block(code: u32) -> bool {
    UNASSIGNED_IN_RIGHT_TO_LEFT_BLOCKS
        .iter()
        .any(|&(first, last)| (first..=last).contains(&code))
}

fn oracle_is_right_to_left(code: u32) -> bool {
    RIGHT_TO_LEFT_RANGES
        .iter()
        .any(|&(first, last)| (first..=last).contains(&code))
}

fn try_markdown_direction(text: &str) -> Option<TextDirection> {
    let document = read_markdown(&format!("\u{200b}{text}")).ok()?.document;
    let DocumentBlock::Paragraph(paragraph) = &document.sections[0].blocks[0] else {
        panic!("expected a paragraph for {text:?}");
    };
    Some(paragraph.style.direction)
}

fn markdown_direction(text: &str) -> TextDirection {
    try_markdown_direction(text).expect("Markdown reads")
}

fn docx_paragraph_directions(extension: &str, paragraphs: &[&str]) -> Vec<bool> {
    let directory = tempfile::tempdir().unwrap();
    let input = common::write_file(
        directory.path(),
        &format!("paragraphs.{extension}"),
        paragraphs.join("\n\n"),
    );
    let output = common::convert_to(&input, OutputFormat::Docx);
    let xml = common::packages::zip_part(&output, "word/document.xml");
    xml.split("<w:p>")
        .skip(1)
        .filter(|paragraph| paragraph.contains("<w:t"))
        .map(|paragraph| paragraph.contains("<w:bidi/>"))
        .collect()
}

fn pdf_direction(text: &str) -> TextDirection {
    let directory = tempfile::tempdir().unwrap();
    let content = format!("BT 72 720 Td ({text}) Tj ET");
    let mut bytes = format!(
        "%PDF-1.7\n\
1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R >>\nendobj\n\
4 0 obj\n<< /Length {} >>\nstream\n",
        content.len()
    )
    .into_bytes();
    bytes.extend_from_slice(content.as_bytes());
    bytes.extend_from_slice(b"\nendstream\nendobj\ntrailer << /Root 1 0 R >>\n%%EOF\n");
    let path = common::write_file(directory.path(), "direction.pdf", bytes);
    let report = read_pdf(&path).expect("PDF reads");
    let DocumentPageContent::Semantic(elements) = &report.document.pages[0].content else {
        panic!("expected semantic text");
    };
    let PageElementContent::Paragraph(paragraph) = &elements[0].content else {
        panic!("expected a paragraph");
    };
    paragraph.style.direction
}

fn direction(rtl: bool) -> TextDirection {
    if rtl {
        TextDirection::RightToLeft
    } else {
        TextDirection::LeftToRight
    }
}

fn cases() -> Vec<(String, bool)> {
    let rtl = |text: String| (text, true);
    let ltr = |text: String| (text, false);
    vec![
        rtl(format!("{RLM}abc 123")),
        ltr(format!("{LRM}{HEBREW} abc")),
        rtl(format!("{ALM}abc")),
        rtl(format!("{RLM}{LRM}abc")),
        ltr(format!("{LRM}{RLM}{HEBREW}")),
        rtl(format!("{ADLAM} abc")),
        rtl(format!("{HANIFI_ROHINGYA} abc")),
        rtl(format!("{OLD_HUNGARIAN} abc")),
        rtl(format!("{PHOENICIAN} abc")),
        rtl(format!("{MENDE_KIKAKUI} abc")),
        rtl(format!("{IMPERIAL_ARAMAIC} abc")),
        rtl("\u{608} abc".into()),
        rtl("\u{6fd} abc".into()),
        rtl("\u{fbb2} abc".into()),
        rtl(format!("12 (!?) \u{1f600} {ADLAM}")),
        ltr(format!("12 (!?) \u{1f600} abc {ADLAM}")),
        rtl(format!("\u{661}\u{662} {HEBREW}")),
        ltr(format!("abc {ADLAM}")),
        rtl(format!("{ARABIC} abc")),
        ltr(format!("abc {ARABIC}")),
        ltr("123 ... \u{1f600}".into()),
        ltr(format!("\u{2067}{HEBREW}\u{2069} abc")),
        ltr(format!("\u{2067}{HEBREW}")),
        ltr(format!("\u{2067}\u{2066}abc\u{2069}{HEBREW}\u{2069} abc")),
        rtl(format!("\u{2069}{HEBREW}")),
        ltr(format!("\u{2068}{HEBREW}\u{2069} abc")),
        rtl(format!("\u{2066}abc\u{2069} {HEBREW}")),
        rtl(format!("\u{5b0}\u{300}{HEBREW}")),
        rtl(format!("\u{10a01}{HEBREW}")),
        rtl(format!("\u{ae9}{HEBREW}")),
        ltr(format!("\u{36f}{HEBREW}")),
        rtl("\u{88f}".into()),
        rtl("\u{88f} abc".into()),
        rtl("\u{897}abc".into()),
        rtl("\u{10d50} abc".into()),
        rtl("\u{10ec2} abc".into()),
    ]
}

#[test]
fn markdown_direction_follows_the_first_strong_character() {
    for (text, rtl) in cases() {
        let expected = direction(rtl);
        assert_eq!(markdown_direction(&text), expected, "{text:?}");
    }
}

#[test]
fn docx_bidi_follows_the_first_strong_character_for_markdown_and_plain_text() {
    let cases = cases();
    let texts = cases
        .iter()
        .map(|(text, _)| text.as_str())
        .collect::<Vec<_>>();
    let expected = cases.iter().map(|&(_, rtl)| rtl).collect::<Vec<_>>();
    for extension in ["md", "txt"] {
        assert_eq!(
            docx_paragraph_directions(extension, &texts),
            expected,
            "{extension}"
        );
    }
}

#[test]
fn pdf_direction_uses_the_same_first_strong_rule() {
    for (text, rtl) in cases() {
        if text.chars().any(|c| matches!(c, '(' | ')' | '\\')) {
            continue;
        }
        let expected = direction(rtl);
        assert_eq!(pdf_direction(&text), expected, "{text:?}");
    }
}

#[test]
fn classifier_matches_the_unicode_database_over_every_code_point() {
    for code in 0..=0x10ffff_u32 {
        let Some(character) = char::from_u32(code) else {
            continue;
        };
        let newer_alphabetic =
            oracle_is_unassigned_in_right_to_left_block(code) && character.is_alphabetic();
        let expected = direction(oracle_is_right_to_left(code) || newer_alphabetic);
        match try_markdown_direction(&character.to_string()) {
            Some(actual) => assert_eq!(actual, expected, "U+{code:04X}"),
            None => assert_eq!(expected, TextDirection::LeftToRight, "U+{code:04X}"),
        }
    }
}
