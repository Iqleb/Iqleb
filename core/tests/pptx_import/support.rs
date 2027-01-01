use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use iqleb_core::rich_content::{
    read_pptx, ObjectContent, Presentation, ShapeContent, SlideElement, SlideObject,
    SlideParagraph, TextBody,
};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

pub(super) type Parts = Vec<(String, Vec<u8>)>;

pub(super) fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("pptx")
        .join(name)
}

pub(super) fn packaged(deck: &str) -> PathBuf {
    ["pptx", "ppsx"]
        .iter()
        .map(|extension| fixture(&format!("{deck}.{extension}")))
        .find(|path| path.is_file())
        .unwrap_or_else(|| panic!("no packaged fixture for {deck}"))
}

pub(super) fn parts(deck: &str) -> Parts {
    let mut archive =
        zip::ZipArchive::new(fs::File::open(packaged(deck)).expect("open fixture")).expect("zip");
    (0..archive.len())
        .map(|index| {
            let mut entry = archive.by_index(index).expect("fixture entry");
            let mut bytes = Vec::new();
            std::io::Read::read_to_end(&mut entry, &mut bytes).expect("read fixture entry");
            (entry.name().expect("entry name").to_string(), bytes)
        })
        .collect()
}

pub(super) fn set(parts: &mut Parts, name: &str, bytes: impl Into<Vec<u8>>) {
    let bytes = bytes.into();
    match parts.iter_mut().find(|(part, _)| part == name) {
        Some(entry) => entry.1 = bytes,
        None => parts.push((name.to_owned(), bytes)),
    }
}

pub(super) fn text_of(parts: &Parts, name: &str) -> String {
    let bytes = &parts.iter().find(|(part, _)| part == name).expect("part").1;
    String::from_utf8(bytes.clone()).expect("UTF-8 part")
}

pub(super) fn write(directory: &Path, file: &str, parts: &Parts) -> PathBuf {
    let path = directory.join(file);
    let mut writer = ZipWriter::new(fs::File::create(&path).expect("create deck"));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, bytes) in parts {
        writer
            .start_file(name.as_str(), options)
            .expect("start part");
        writer.write_all(bytes).expect("write part");
    }
    writer.finish().expect("finish deck");
    path
}

pub(super) fn deck(name: &str) -> (TempDir, PathBuf) {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = packaged(name);
    let path = directory
        .path()
        .join(source.file_name().expect("fixture name"));
    fs::copy(&source, &path).expect("copy fixture");
    (directory, path)
}

pub(super) fn presentation(name: &str) -> Presentation {
    let (_directory, path) = deck(name);
    read_pptx(&path).expect("read deck").presentation
}

pub(super) fn refusal(parts: &Parts, file: &str) -> (String, String) {
    let directory = tempfile::tempdir().expect("tempdir");
    let path = write(directory.path(), file, parts);
    let error = read_pptx(&path).expect_err("hostile deck must be refused");
    (error.kind().to_owned(), error.to_string())
}

pub(super) fn objects(presentation: &Presentation, slide: usize) -> Vec<&SlideObject> {
    presentation.slides[slide]
        .elements
        .iter()
        .map(|element| match element {
            SlideElement::Object(object) => object.as_ref(),
            other => panic!("PPTX import produces objects only, got {other:?}"),
        })
        .collect()
}

pub(super) fn named<'a>(
    presentation: &'a Presentation,
    slide: usize,
    name: &str,
) -> &'a SlideObject {
    fn find<'a>(objects: &[&'a SlideObject], name: &str) -> Option<&'a SlideObject> {
        objects.iter().find_map(|object| {
            if object.name.as_deref() == Some(name) {
                return Some(*object);
            }
            match &object.content {
                ObjectContent::Group(children) => find(&children.iter().collect::<Vec<_>>(), name),
                _ => None,
            }
        })
    }
    find(&objects(presentation, slide), name).unwrap_or_else(|| panic!("no object named {name}"))
}

pub(super) fn shape_content(object: &SlideObject) -> &ShapeContent {
    match &object.content {
        ObjectContent::Shape(shape) => shape,
        other => panic!("not a shape: {other:?}"),
    }
}

pub(super) fn text_body(object: &SlideObject) -> &TextBody {
    shape_content(object).text.as_ref().expect("text body")
}

pub(super) fn paragraphs(object: &SlideObject) -> &[SlideParagraph] {
    &text_body(object).paragraphs
}

pub(super) fn plain(paragraph: &SlideParagraph) -> String {
    paragraph
        .paragraph
        .runs
        .iter()
        .map(|run| run.text.as_str())
        .collect()
}

pub(super) const SLIDE_PART: &str = "ppt/slides/slide1.xml";

pub(super) fn text_shape(
    id: u32,
    frame_pt: (f32, f32, f32, f32),
    body: &str,
    paragraphs: &str,
) -> String {
    let [x, y, w, h] =
        [frame_pt.0, frame_pt.1, frame_pt.2, frame_pt.3].map(|value| (value * 12_700.0) as i64);
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="Box {id}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr {body}/><a:lstStyle/>{paragraphs}</p:txBody></p:sp>"#
    )
}

pub(super) fn paragraph_xml(properties: &str, text: &str) -> String {
    format!(
        r#"<a:p><a:pPr {properties}</a:pPr><a:r><a:rPr lang="en-US" sz="2000"/><a:t>{text}</a:t></a:r></a:p>"#
    )
}

pub(super) fn deck_with_slide(background: &str, shapes: &str) -> Parts {
    let mut deck = parts("powerpoint-shaped");
    let slide = text_of(&deck, SLIDE_PART);
    let start = slide.find("</p:grpSpPr>").expect("group properties") + "</p:grpSpPr>".len();
    let end = slide.find("</p:spTree>").expect("shape tree end");
    let slide = format!("{}{shapes}{}", &slide[..start], &slide[end..]).replacen(
        "<p:cSld>",
        &format!("<p:cSld>{background}"),
        1,
    );
    set(&mut deck, SLIDE_PART, slide);
    deck
}

pub(super) fn read_parts(parts: &Parts) -> Presentation {
    let directory = tempfile::tempdir().expect("tempdir");
    let path = write(directory.path(), "built.pptx", parts);
    read_pptx(&path).expect("read built deck").presentation
}

pub(super) fn scene_of(presentation: &Presentation) -> iqleb_core::slide_render::Scene<'_> {
    iqleb_core::slide_render::layout(
        presentation,
        &iqleb_core::slide_render::RenderLimits::default(),
        &iqleb_core::ConversionCancellation::new(),
    )
    .expect("the deck lays out")
}

pub(super) fn text_lines(presentation: &Presentation) -> Vec<(f32, f32)> {
    let scene = scene_of(presentation);
    let mut lines: Vec<(f32, f32)> = scene.pages[0]
        .ops
        .iter()
        .filter_map(|op| match op {
            iqleb_core::slide_render::Op::Text(text) => Some((text.matrix.e, text.matrix.f)),
            _ => None,
        })
        .collect();
    lines.dedup_by(|a, b| (a.1 - b.1).abs() < 0.01);
    lines
}

pub(super) const IMAGE_RELATIONSHIP: &str = "rPic";

pub(super) fn with_image(mut parts: Parts) -> Parts {
    let name = "ppt/slides/_rels/slide1.xml.rels";
    let relationships = text_of(&parts, name).replacen(
        "</Relationships>",
        &format!(
            r#"<Relationship Id="{IMAGE_RELATIONSHIP}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image1.png"/></Relationships>"#
        ),
        1,
    );
    set(&mut parts, name, relationships);
    parts
}

pub(super) fn picture_xml(id: u32, frame_pt: (f32, f32, f32, f32), crop: &str) -> String {
    let [x, y, w, h] =
        [frame_pt.0, frame_pt.1, frame_pt.2, frame_pt.3].map(|value| (value * 12_700.0) as i64);
    format!(
        r#"<p:pic><p:nvPicPr><p:cNvPr id="{id}" name="Picture {id}"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="{IMAGE_RELATIONSHIP}"/>{crop}<a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#
    )
}

pub(super) fn table_xml(
    id: u32,
    frame_pt: (f32, f32, f32, f32),
    properties: &str,
    grid: &[i64],
    rows: &[(i64, &[&str])],
) -> String {
    let [x, y, w, h] =
        [frame_pt.0, frame_pt.1, frame_pt.2, frame_pt.3].map(|value| (value * 12_700.0) as i64);
    let columns: String = grid
        .iter()
        .map(|width| format!(r#"<a:gridCol w="{width}"/>"#))
        .collect();
    let rows: String = rows
        .iter()
        .map(|(height, cells)| {
            let cells: String = cells
                .iter()
                .map(|cell| {
                    format!(
                        r#"<a:tc><a:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US" sz="1200"/><a:t>cell</a:t></a:r></a:p></a:txBody><a:tcPr>{cell}</a:tcPr></a:tc>"#
                    )
                })
                .collect();
            format!(r#"<a:tr h="{height}">{cells}</a:tr>"#)
        })
        .collect();
    format!(
        r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="{id}" name="Table {id}"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table"><a:tbl><a:tblPr {properties}</a:tblPr><a:tblGrid>{columns}</a:tblGrid>{rows}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>"#
    )
}

pub(super) fn with_table_styles(mut parts: Parts, styles: &str) -> Parts {
    set(&mut parts, "ppt/tableStyles.xml", styles);
    let relationships = text_of(&parts, "ppt/_rels/presentation.xml.rels").replacen(
        "</Relationships>",
        r#"<Relationship Id="rTS" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/tableStyles" Target="tableStyles.xml"/></Relationships>"#,
        1,
    );
    set(&mut parts, "ppt/_rels/presentation.xml.rels", relationships);
    let types = text_of(&parts, "[Content_Types].xml").replacen(
        "</Types>",
        r#"<Override PartName="/ppt/tableStyles.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.tableStyles+xml"/></Types>"#,
        1,
    );
    set(&mut parts, "[Content_Types].xml", types);
    parts
}

pub(super) fn ops_of(presentation: &Presentation) -> Vec<iqleb_core::slide_render::Op> {
    scene_of(presentation).pages[0].ops.clone()
}

pub(super) fn box_of(path: &iqleb_core::slide_render::PathOp) -> (f32, f32, f32, f32) {
    use iqleb_core::slide_render::Segment;
    let points: Vec<(f32, f32)> = path
        .segments
        .iter()
        .filter_map(|segment| match segment {
            Segment::Move(x, y) | Segment::Line(x, y) => Some((*x, *y)),
            _ => None,
        })
        .collect();
    let (left, right) = points
        .iter()
        .fold((f32::MAX, f32::MIN), |(l, r), p| (l.min(p.0), r.max(p.0)));
    let (top, bottom) = points
        .iter()
        .fold((f32::MAX, f32::MIN), |(t, b), p| (t.min(p.1), b.max(p.1)));
    (left, top, right - left, bottom - top)
}

pub(super) fn constructs(presentation: &Presentation) -> Vec<&str> {
    presentation
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.construct.as_str())
        .collect()
}
