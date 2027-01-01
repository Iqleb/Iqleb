use iqleb_core::{convert, OutputFormat};

use super::support::*;
use crate::common::options::options_for;

const FRAME: (f32, f32, f32, f32) = (100.0, 50.0, 200.0, 100.0);
const PATTERN: &str = r#"<a:pattFill prst="ltUpDiag"><a:fgClr><a:srgbClr val="FF0000"/></a:fgClr><a:bgClr><a:srgbClr val="FFFFFF"/></a:bgClr></a:pattFill>"#;

fn cell(fill: &str) -> Parts {
    let table = table_xml(7, FRAME, ">", &[2_540_000], &[(1_270_000, &[fill])]);
    with_image(deck_with_slide("", &table))
}

fn losses(parts: &Parts) -> Vec<(String, Vec<usize>)> {
    scene_of(&read_parts(parts))
        .report
        .downgrades
        .into_iter()
        .collect()
}

fn with_comments(mut parts: Parts) -> Parts {
    let name = "ppt/slides/_rels/slide1.xml.rels";
    let relationships = text_of(&parts, name).replacen(
        "</Relationships>",
        r#"<Relationship Id="rComments" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="../comments/comment1.xml"/></Relationships>"#,
        1,
    );
    set(&mut parts, name, relationships);
    set(
        &mut parts,
        "ppt/comments/comment1.xml",
        r#"<?xml version="1.0" encoding="UTF-8"?><p:cmLst xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"/>"#,
    );
    parts
}

#[test]
fn a_cell_fill_that_is_not_kept_is_named_in_pdf_and_image_output() {
    let directory = tempfile::tempdir().unwrap();
    let input = write(directory.path(), "deck.pptx", &cell(PATTERN));
    for to in [OutputFormat::Pdf, OutputFormat::Png] {
        let output = directory.path().join(format!("out.{}", to.extension()));
        let mut options = options_for(to);
        options.sheet = Some(iqleb_core::SheetSelector::Index(0));
        let report = convert(&input, &output, &options, |_| {}).unwrap();
        assert!(
            report
                .notes
                .iter()
                .any(|note| note.contains("table cell fill on slide 1")),
            "{to:?}: {:?}",
            report.notes
        );
    }
}

#[test]
fn every_cell_fill_that_is_not_kept_is_reported_and_a_kept_one_is_not() {
    let picture = format!(
        r#"<a:blipFill><a:blip r:embed="{IMAGE_RELATIONSHIP}"/><a:stretch><a:fillRect/></a:stretch></a:blipFill>"#
    );
    for fill in [PATTERN, &picture, "<a:grpFill/>"] {
        assert_eq!(
            losses(&cell(fill)),
            [("table cell fill".to_owned(), vec![1])],
            "{fill}"
        );
    }
    for fill in [
        "",
        "<a:noFill/>",
        r#"<a:solidFill><a:srgbClr val="FF0000"/></a:solidFill>"#,
        r#"<a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="FF0000"/></a:gs><a:gs pos="100000"><a:srgbClr val="0000FF"/></a:gs></a:gsLst><a:lin ang="0"/></a:gradFill>"#,
    ] {
        assert!(losses(&cell(fill)).is_empty(), "{fill}");
    }
}

#[test]
fn the_fill_of_a_cell_under_a_merge_is_not_a_loss() {
    let table = table_xml(7, FRAME, ">", &[1, 1], &[(1, &["", PATTERN])]);
    let (first, second) = table.split_at(table.rfind("<a:tc>").unwrap());
    for merge in ["hMerge", "vMerge"] {
        let covered = second.replacen("<a:tc>", &format!("<a:tc {merge}=\"1\">"), 1);
        let parts = deck_with_slide("", &format!("{first}{covered}"));
        assert!(losses(&parts).is_empty(), "{merge}");
    }
}

#[test]
fn comments_of_a_slide_are_reported() {
    let parts = with_comments(deck_with_slide("", ""));
    assert_eq!(losses(&parts), [("comments".to_owned(), vec![1])]);
    assert!(losses(&deck_with_slide("", "")).is_empty());
}

#[test]
fn a_stretched_picture_fill_with_an_empty_crop_is_not_a_loss_of_the_drawing() {
    let shape = format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="9" name="Filled"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="1270000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:blipFill><a:blip r:embed="{IMAGE_RELATIONSHIP}"/><a:srcRect/><a:stretch><a:fillRect/></a:stretch></a:blipFill></p:spPr></p:sp>"#
    );
    assert!(losses(&with_image(deck_with_slide("", &shape))).is_empty());
}

#[test]
fn the_plain_diagonal_patterns_are_hatches() {
    use iqleb_core::rich_content::ShapeFill;
    for (preset, angle) in [
        ("upDiag", Some(450)),
        ("dnDiag", Some(1350)),
        ("zigZag", None),
    ] {
        let shape = format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="9" name="Filled"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="1270000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:pattFill prst="{preset}"><a:fgClr><a:srgbClr val="FF0000"/></a:fgClr></a:pattFill></p:spPr></p:sp>"#
        );
        let parts = deck_with_slide("", &shape);
        let presentation = read_parts(&parts);
        let found = match &shape_content(named(&presentation, 0, "Filled")).fill {
            ShapeFill::Hatch(hatch) => Some(hatch.angle_tenths),
            _ => None,
        };
        assert_eq!(found, angle, "{preset}");
        assert_eq!(losses(&parts).is_empty(), angle.is_some(), "{preset}");
    }
}
