use super::docx_import_support::{diagnostic_constructs, document_parts, fixture, paragraph_texts};
use crate::common::options::options_for;
use iqleb_core::rich_content::{read_docx, Document, DocumentBlock, Image};
use iqleb_core::{convert, OutputFormat};

fn document(body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:wpg="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:v="urn:schemas-microsoft-com:vml"><w:body>{body}<w:sectPr/></w:body></w:document>"#
    )
}

fn read(body: &str) -> Document {
    let (_temp, path) = fixture(&document_parts(&document(body)));
    read_docx(&path).expect("group DOCX imports").document
}

fn picture(alt: &str, width: u32, height: u32) -> String {
    format!(
        r#"<pic:pic><pic:nvPicPr><pic:cNvPr id="1" name="p" descr="{alt}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rImage"><a:extLst><a:ext uri="x"/></a:extLst></a:blip></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{width}" cy="{height}"/></a:xfrm></pic:spPr></pic:pic>"#
    )
}

fn scale(width: u32, height: u32, child_width: u32, child_height: u32) -> String {
    format!(
        r#"<wpg:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{width}" cy="{height}"/><a:chOff x="0" y="0"/><a:chExt cx="{child_width}" cy="{child_height}"/></a:xfrm></wpg:grpSpPr>"#
    )
}

fn drawing(content: &str) -> String {
    format!(
        r#"<w:drawing><wp:inline><wp:extent cx="3000" cy="2000"/><wp:docPr id="9" name="Group" descr="whole group"/><a:graphic><a:graphicData>{content}</a:graphicData></a:graphic></wp:inline></w:drawing>"#
    )
}

fn group(content: &str) -> String {
    drawing(&format!(
        "<wpg:wgp>{}{content}</wpg:wgp>",
        scale(3000, 2000, 6000, 1000)
    ))
}

fn run(content: &str) -> String {
    format!("<w:r>{content}</w:r>")
}

fn images(document: &Document) -> Vec<&Image> {
    document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .filter_map(|block| match block {
            DocumentBlock::Image(image) => Some(image),
            _ => None,
        })
        .collect()
}

fn inline_pictures(document: &Document) -> usize {
    document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => Some(&paragraph.runs),
            _ => None,
        })
        .flatten()
        .filter(|run| run.image.is_some())
        .count()
}

fn seen(document: &Document) -> Vec<(Option<&str>, i64, i64)> {
    images(document)
        .into_iter()
        .map(|image| {
            let size = image.size.expect("picture size");
            (image.alt_text.as_deref(), size.width_emu, size.height_emu)
        })
        .collect()
}

fn three() -> String {
    [
        picture("one", 1000, 500),
        format!(
            "<wpg:grpSp>{}{}</wpg:grpSp>",
            scale(2000, 1000, 1000, 1000),
            picture("two", 100, 100)
        ),
        picture("", 400, 10),
    ]
    .concat()
}

const THREE: [(Option<&str>, i64, i64); 3] = [
    (Some("one"), 500, 1000),
    (Some("two"), 100, 200),
    (Some("whole group"), 200, 20),
];

#[test]
fn every_picture_of_a_group_is_read_in_order_with_its_own_size() {
    let document = read(&format!("<w:p>{}</w:p>", run(&group(&three()))));
    assert_eq!(seen(&document), THREE);
    assert!(document.diagnostics.is_empty());
}

#[test]
fn a_group_that_word_wraps_in_alternate_content_is_read_from_its_drawing() {
    let wrapped = format!(
        r#"<mc:AlternateContent><mc:Choice Requires="wpg">{}</mc:Choice><mc:Choice Requires="wps"><w:t>other</w:t></mc:Choice><mc:Fallback><w:pict><v:group/></w:pict></mc:Fallback></mc:AlternateContent><w:t>after</w:t>"#,
        group(&three())
    );
    let document = read(&format!(
        "<w:p>{}</w:p><w:p>{}</w:p>",
        run(&wrapped),
        run("<w:t>next</w:t>")
    ));
    assert_eq!(paragraph_texts(&document), ["after", "next"]);
    assert_eq!(inline_pictures(&document), 3);
    let alone = wrapped.replace("<w:t>after</w:t>", "");
    let document = read(&format!("<w:p>{}</w:p>", run(&alone)));
    assert_eq!(seen(&document), THREE);
    assert!(document.diagnostics.is_empty());
}

#[test]
fn the_inline_image_note_counts_every_picture_of_a_group() {
    let body = format!(
        "<w:p>{}{}</w:p>",
        run("<w:t>Text</w:t>"),
        run(&group(&three()))
    );
    let (temp, path) = fixture(&document_parts(&document(&body)));
    let options = options_for(OutputFormat::Html);
    let report = convert(&path, &temp.path().join("out.html"), &options, |_| {}).expect("converts");
    let messages = report
        .document
        .expect("document report")
        .diagnostics
        .into_iter()
        .map(|note| note.message)
        .collect::<Vec<_>>();
    assert!(
        messages
            .iter()
            .any(|message| message.starts_with("Inline images written as text: 3.")),
        "{messages:?}"
    );
}

#[test]
fn shapes_and_linked_pictures_of_a_group_are_reported_beside_the_kept_picture() {
    let shape = r#"<wps:wsp><wps:spPr/><wps:txbx><w:txbxContent><w:p><w:r><w:t>label</w:t></w:r></w:p></w:txbxContent></wps:txbx></wps:wsp>"#;
    let linked = picture("linked", 10, 10).replace("r:embed=\"rImage\"", "r:link=\"rImage\"");
    let unnamed = picture("unnamed", 10, 10).replace("rImage", "rAbsent");
    for left_out in [shape, linked.as_str(), unnamed.as_str()] {
        let content = format!("{}{left_out}", picture("one", 1000, 500));
        let document = read(&format!("<w:p>{}</w:p>", run(&group(&content))));
        assert_eq!(seen(&document), THREE[..1]);
        assert_eq!(diagnostic_constructs(&document), ["drawing"]);
    }
}

#[test]
fn a_picture_in_a_text_box_of_a_group_keeps_its_own_size_and_text() {
    let inner = drawing(&picture("ignored", 7, 7)).replace("whole group", "inner");
    let shape = format!(
        r#"<wps:wsp><wps:spPr><a:xfrm><a:ext cx="50" cy="50"/></a:xfrm></wps:spPr><wps:txbx><w:txbxContent><w:p><w:r>{inner}</w:r></w:p></w:txbxContent></wps:txbx></wps:wsp>"#
    );
    let content = format!(
        "{}{shape}{}",
        picture("one", 1000, 500),
        picture("two", 200, 100)
    );
    let document = read(&format!("<w:p>{}</w:p>", run(&group(&content))));
    assert_eq!(
        seen(&document),
        [
            THREE[0],
            (Some("inner"), 3000, 2000),
            (Some("two"), 100, 200)
        ]
    );
}

#[test]
fn a_single_picture_outside_a_group_keeps_the_size_and_text_of_its_drawing() {
    let document = read(&format!(
        "<w:p>{}</w:p>",
        run(&drawing(&picture("own", 7, 7)))
    ));
    assert_eq!(seen(&document), [(Some("whole group"), 3000, 2000)]);
}

#[test]
fn the_text_of_a_drawing_is_not_repeated_for_every_picture_in_it() {
    let pictures = [picture("", 10, 10), picture("", 10, 10)].concat();
    let grouped = read(&format!("<w:p>{}</w:p>", run(&group(&pictures))));
    let loose = read(&format!("<w:p>{}</w:p>", run(&drawing(&pictures))));
    for document in [grouped, loose] {
        let texts = images(&document)
            .into_iter()
            .map(|image| image.alt_text.as_deref())
            .collect::<Vec<_>>();
        assert_eq!(texts, [Some("whole group"), None]);
    }
}

#[test]
fn an_empty_fallback_after_the_group_raises_no_note() {
    let wrapped = format!(
        r#"<mc:AlternateContent><mc:Choice Requires="wpg">{}</mc:Choice><mc:Fallback/></mc:AlternateContent>"#,
        group(&three())
    );
    let document = read(&format!("<w:p>{}</w:p>", run(&wrapped)));
    assert_eq!(seen(&document), THREE);
    assert!(document.diagnostics.is_empty());
}

#[test]
fn a_later_item_of_the_group_does_not_change_the_size_of_a_picture() {
    let ink = r#"<w14:contentPart xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml"><w14:xfrm><a:ext cx="77" cy="77"/></w14:xfrm></w14:contentPart>"#;
    let content = format!("{}{ink}", picture("one", 1000, 500));
    let document = read(&format!("<w:p>{}</w:p>", run(&group(&content))));
    assert_eq!(seen(&document), THREE[..1]);
}

#[test]
fn a_picture_scaled_down_to_nothing_in_one_direction_has_no_size() {
    let squeezed = format!(
        "<wpg:grpSp>{}{}</wpg:grpSp>",
        scale(1, 1000, 1000, 1000),
        picture("thin", 100, 100)
    );
    let document = read(&format!("<w:p>{}</w:p>", run(&group(&squeezed))));
    assert_eq!(images(&document).len(), 1);
    assert_eq!(images(&document)[0].size, None);
    assert_eq!(diagnostic_constructs(&document), ["drawing layout"]);
}

#[test]
fn alternate_content_inside_a_group_gives_its_picture_once() {
    let choice = |content: &str| format!(r#"<mc:Choice Requires="x">{content}</mc:Choice>"#);
    let fallback = |content: &str| format!("<mc:Fallback>{content}</mc:Fallback>");
    let wrap = |content: String| format!("<mc:AlternateContent>{content}</mc:AlternateContent>");
    let one = picture("one", 1000, 500);
    let other = picture("other", 1000, 500);
    for content in [
        wrap(choice(&one) + &fallback(&other)),
        wrap(choice("") + &fallback(&one)),
    ] {
        let document = read(&format!("<w:p>{}</w:p>", run(&group(&content))));
        assert_eq!(seen(&document), THREE[..1]);
    }
    let after = [
        wrap(choice(&one) + &fallback(&other)),
        wrap(choice("") + &fallback(&picture("two", 200, 100))),
    ]
    .concat();
    let nested = wrap(choice(&(one.clone() + &wrap(choice("")))) + &fallback(&other));
    let document = read(&format!("<w:p>{}</w:p>", run(&group(&after))));
    assert_eq!(seen(&document), [THREE[0], (Some("two"), 100, 200)]);
    let document = read(&format!("<w:p>{}</w:p>", run(&group(&nested))));
    assert_eq!(seen(&document), THREE[..1]);
}

#[test]
fn a_group_without_its_own_size_keeps_the_sizes_of_its_pictures() {
    let content = format!(
        "<wpg:wgp><wpg:grpSpPr/>{}</wpg:wgp>",
        picture("one", 10, 20)
    );
    let document = read(&format!("<w:p>{}</w:p>", run(&drawing(&content))));
    assert_eq!(seen(&document), [(Some("one"), 10, 20)]);
}
