use super::support::{deck, parts, read_parts, refusal, set, text_of, Parts};
use iqleb_core::rich_content::{inspect_pptx, read_pptx};

const SLIDE: &str = "ppt/slides/slide2.xml";
const SLIDE_RELS: &str = "ppt/slides/_rels/slide2.xml.rels";

#[test]
fn macro_enabled_presentations_are_refused_by_content_type() {
    let mut deck = parts("powerpoint-shaped");
    let types = text_of(&deck, "[Content_Types].xml").replace(
        "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml",
        "application/vnd.ms-powerpoint.presentation.macroEnabled.main+xml",
    );
    set(&mut deck, "[Content_Types].xml", types);
    let (kind, message) = refusal(&deck, "macro.pptm");
    assert_eq!(kind, "active-content", "{message}");
    assert!(message.contains("macro-enabled"), "{message}");
}

#[test]
fn a_vba_project_part_is_refused_before_parsing() {
    let mut deck = parts("powerpoint-shaped");
    set(&mut deck, "ppt/vbaProject.bin", b"vba".to_vec());
    assert_eq!(refusal(&deck, "macro.pptx").0, "active-content");
}

#[test]
fn encrypted_presentations_are_refused_by_name() {
    let directory = tempfile::tempdir().expect("tempdir");
    let path = directory.path().join("locked.pptx");
    let mut bytes = vec![0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
    bytes.resize(4096, 0);
    std::fs::write(&path, bytes).expect("write encrypted stand-in");
    assert_eq!(read_pptx(&path).expect_err("refused").kind(), "encrypted");
}

#[test]
fn remote_images_and_linked_objects_are_refused() {
    for kind in ["image", "oleObject", "video"] {
        let mut deck = parts("powerpoint-shaped");
        let rels = text_of(&deck, SLIDE_RELS).replace(
            "</Relationships>",
            &format!(
                r#"<Relationship Id="rRemote" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}" Target="https://example.com/x" TargetMode="External"/></Relationships>"#
            ),
        );
        set(&mut deck, SLIDE_RELS, rels);
        assert_eq!(
            refusal(&deck, "remote.pptx").0,
            "external-resource",
            "{kind}"
        );
    }
}

#[test]
fn xml_entity_declarations_are_refused() {
    let mut deck = parts("powerpoint-shaped");
    let slide = text_of(&deck, SLIDE).replacen(
        "<p:sld ",
        r#"<!DOCTYPE p:sld [<!ENTITY a "aaaaaaaaaa"><!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;">]><p:sld "#,
        1,
    );
    set(&mut deck, SLIDE, slide);
    let (kind, message) = refusal(&deck, "bomb.pptx");
    assert_ne!(kind, "io", "{message}");
}

#[test]
fn highly_compressed_parts_refuse_within_the_expansion_limit() {
    let mut deck = parts("powerpoint-shaped");
    set(
        &mut deck,
        "ppt/media/padding.bin",
        vec![0u8; 80 * 1024 * 1024],
    );
    assert_eq!(refusal(&deck, "zip-bomb.pptx").0, "limit-exceeded");
}

#[test]
fn group_nesting_beyond_the_limit_is_refused() {
    let mut deck = parts("powerpoint-shaped");
    let open = r#"<p:grpSp><p:nvGrpSpPr><p:cNvPr id="90" name="g"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>"#;
    let nested = format!("{}{}", open.repeat(18), "</p:grpSp>".repeat(18));
    let slide = text_of(&deck, SLIDE).replacen("</p:spTree>", &format!("{nested}</p:spTree>"), 1);
    set(&mut deck, SLIDE, slide);
    assert_eq!(refusal(&deck, "deep.pptx").0, "limit-exceeded");
}

#[test]
fn a_slide_relationship_to_a_missing_part_is_malformed() {
    let mut deck = parts("powerpoint-shaped");
    deck.retain(|(name, _)| name != "ppt/slides/slide3.xml");
    assert_ne!(refusal(&deck, "missing.pptx").0, "io");
}

#[test]
fn inspection_reads_without_changing_the_source() {
    let (_directory, path) = deck("powerpoint-shaped");
    let before = std::fs::read(&path).expect("read before");
    let inspection = inspect_pptx(&path).expect("inspect");
    assert_eq!(inspection.slides, 4);
    assert_eq!(std::fs::read(&path).expect("read after"), before);
}

#[test]
fn a_densely_cross_linked_package_is_walked_once_per_part() {
    let mut deck = parts("powerpoint-shaped");
    let count = 24;
    for index in 0..count {
        let links = (0..count)
            .filter(|other| *other != index)
            .map(|other| {
                format!(
                    r#"<Relationship Id="r{other}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXml" Target="a{other}.xml"/>"#
                )
            })
            .collect::<String>();
        set(&mut deck, &format!("ppt/extra/a{index}.xml"), "<x/>");
        set(
            &mut deck,
            &format!("ppt/extra/_rels/a{index}.xml.rels"),
            format!(
                r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{links}</Relationships>"#
            ),
        );
    }
    let directory = tempfile::tempdir().expect("tempdir");
    let path = super::support::write(directory.path(), "dense.pptx", &deck);
    assert_eq!(
        read_pptx(&path)
            .expect("dense graph reads")
            .presentation
            .slides
            .len(),
        4
    );
}

fn family(name: &str, levels: usize) -> Parts {
    let mut deck = parts("powerpoint-shaped");
    for (part, bytes) in &mut deck {
        if part == SLIDE {
            let nested = format!(
                "<p:cSld>{}{}",
                "<p:extLst>".repeat(levels),
                "</p:extLst>".repeat(levels)
            );
            *bytes = String::from_utf8(bytes.clone())
                .expect("UTF-8 slide")
                .replacen("<p:cSld>", &nested, 1)
                .into_bytes();
        }
        *part = part.replace("slide2.xml", name);
        if let Ok(text) = String::from_utf8(bytes.clone()) {
            *bytes = text.replace("slide2.xml", name).into_bytes();
        }
    }
    deck
}

#[test]
fn every_selected_part_passes_the_validation() {
    for name in ["slide2.xml", "slide2.part", "slide2"] {
        let (kind, message) = refusal(&family(name, 40), "deck.pptx");
        assert_eq!(kind, "limit-exceeded", "{name}: {message}");
    }
}

#[test]
fn a_valid_selected_part_still_reads() {
    let [renamed, plain] =
        ["slide2.part", "slide2.xml"].map(|name| read_parts(&family(name, 2)).slides);
    assert_eq!(renamed, plain);
}
