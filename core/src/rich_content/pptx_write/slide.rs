use std::collections::{BTreeMap, BTreeSet};

use super::super::odp::pictures::natural_size_emu;
use super::super::{
    AutoFit, BitmapFill, BitmapMode, Bullet, CanvasRect, CellBorders, DiagnosticAction,
    FidelityImpact, Image, MediaId, ObjectContent, ObjectDetail, ObjectFrame, PresetGeometry,
    RgbColor, RunDetail, ShapeContent, ShapeFill, ShapeGeometry, SimpleTable, Slide, SlideElement,
    SlideObject, SlideParagraph, TextBody,
};
use super::geometry::custom;
use super::package::{DRAWING, EMPTY_GROUP, PRESENTATION, RELATIONSHIPS};
use super::plan::{Plan, SlideSummary};
use super::text::{
    body_properties, color, gradient, hatch, slide_paragraphs, write_paragraph, Extras,
};
use super::{xml_escape, PptxWriteError, XML_DECLARATION};

const TABLE_URI: &str = "http://schemas.openxmlformats.org/drawingml/2006/table";
const PLACEHOLDER_TYPES: [&str; 16] = [
    "title", "body", "ctrTitle", "subTitle", "dt", "sldNum", "ftr", "hdr", "obj", "chart", "tbl",
    "clipArt", "dgm", "media", "sldImg", "pic",
];
const DEFAULT_TILE_EMU: f64 = 914_400.0;
const FULL_TILE_SCALE: f64 = 100_000.0;
const DEFAULT_COLUMN_EMU: i64 = 914_400;
const DEFAULT_ROW_EMU: i64 = 370_840;
const MAX_LINE_EMU: i64 = 20_116_800;

pub(super) struct WrittenSlide {
    pub xml: String,
    pub relationships: String,
}

pub(super) fn write_slide(
    plan: &mut Plan<'_>,
    index: usize,
) -> Result<WrittenSlide, PptxWriteError> {
    let presentation = plan.presentation;
    let slide = &presentation.slides[index];
    let number = u32::try_from(index + 1).unwrap_or(u32::MAX);
    let (master, layout) = slide
        .layout
        .filter(|reference| {
            plan.masters
                .get(reference.master)
                .is_some_and(|master| reference.layout < master.layouts.len())
        })
        .map_or((0, 0), |reference| (reference.master, reference.layout));
    let layout_number = plan.layout_number(master, layout);
    let mut writer = SlideWriter {
        plan,
        number,
        xml: String::new(),
        relationships: format!(
            "<Relationship Id=\"rId1\" Type=\"{RELATIONSHIPS}/slideLayout\" Target=\"../slideLayouts/slideLayout{layout_number}.xml\"/>"
        ),
        next_relationship: 2,
        pictures_by_media: BTreeMap::new(),
        links: BTreeMap::new(),
        reserved: BTreeSet::new(),
        used: BTreeSet::new(),
        next_id: 2,
        objects: 0,
        pictures: 0,
    };
    let mut elements = Vec::new();
    for element in &slide.elements {
        elements.push(element_object(element));
    }
    for object in &elements {
        writer.claim_ids(object);
    }
    let mut top_level = 0;
    for object in &elements {
        if writer.object(object)? {
            top_level += 1;
        }
    }
    writer.slide_notes(slide);
    let background = writer.background(slide);
    let SlideWriter {
        xml: shapes,
        relationships,
        pictures,
        plan,
        ..
    } = writer;
    plan.summaries.push(SlideSummary {
        elements: top_level,
        pictures,
    });
    let mut xml = String::from(XML_DECLARATION);
    push!(
        &mut xml,
        "<p:sld xmlns:a=\"{DRAWING}\" xmlns:r=\"{RELATIONSHIPS}\" xmlns:p=\"{PRESENTATION}\""
    );
    if slide.hidden {
        xml.push_str(" show=\"0\"");
    }
    xml.push_str("><p:cSld");
    if let Some(name) = &slide.name {
        push!(&mut xml, " name=\"{}\"", xml_escape(name));
    }
    xml.push('>');
    xml.push_str(&background);
    push!(
        &mut xml,
        "<p:spTree>{EMPTY_GROUP}{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"
    );
    let relationships = format!(
        "{XML_DECLARATION}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{relationships}</Relationships>"
    );
    Ok(WrittenSlide { xml, relationships })
}

fn element_object(element: &SlideElement) -> SlideObject {
    let positioned = |position: &Option<CanvasRect>| ObjectFrame {
        bounds: *position,
        ..ObjectFrame::default()
    };
    match element {
        SlideElement::Object(object) => (**object).clone(),
        SlideElement::Paragraph {
            paragraph,
            position,
        } => SlideObject {
            id: None,
            name: None,
            frame: positioned(position),
            content: ObjectContent::Shape(ShapeContent {
                geometry: ShapeGeometry::Preset(PresetGeometry::Rectangle),
                fill: ShapeFill::None,
                stroke: None,
                text: Some(TextBody {
                    paragraphs: vec![SlideParagraph {
                        paragraph: paragraph.clone(),
                        bullet: Bullet::None,
                        run_details: paragraph
                            .runs
                            .iter()
                            .map(|_| RunDetail::default())
                            .collect(),
                        ..SlideParagraph::default()
                    }],
                    autofit: AutoFit::Unspecified,
                    ..TextBody::default()
                }),
                placeholder: None,
            }),
            detail: ObjectDetail::default(),
        },
        SlideElement::Table { table, position } => SlideObject {
            id: None,
            name: None,
            frame: positioned(position),
            content: ObjectContent::Table(table.clone()),
            detail: ObjectDetail::default(),
        },
        SlideElement::Image { image, position } => SlideObject {
            id: None,
            name: None,
            frame: positioned(position),
            content: ObjectContent::Picture(image.clone()),
            detail: ObjectDetail::default(),
        },
    }
}

struct SlideWriter<'a, 'p> {
    plan: &'a mut Plan<'p>,
    number: u32,
    xml: String,
    relationships: String,
    next_relationship: usize,
    pictures_by_media: BTreeMap<MediaId, String>,
    links: BTreeMap<String, String>,
    reserved: BTreeSet<u32>,
    used: BTreeSet<u32>,
    next_id: u32,
    objects: usize,
    pictures: usize,
}

impl SlideWriter<'_, '_> {
    fn background(&mut self, slide: &Slide) -> String {
        slide
            .background
            .as_ref()
            .and_then(|fill| self.fill(fill, "background"))
            .map_or_else(String::new, |fill| {
                format!("<p:bg><p:bgPr>{fill}<a:effectLst/></p:bgPr></p:bg>")
            })
    }

    fn fill(&mut self, fill: &ShapeFill, place: &str) -> Option<String> {
        let (construct, message) = match fill {
            ShapeFill::None => return Some("<a:noFill/>".to_owned()),
            ShapeFill::Solid(rgb) => return Some(color(*rgb)),
            ShapeFill::Gradient(fill) => return Some(gradient(fill)),
            ShapeFill::Hatch(fill) => return Some(hatch(fill)),
            ShapeFill::Bitmap(fill) => match self.bitmap(fill) {
                Some(xml) => return Some(xml),
                None => (
                    "bitmap fill".to_owned(),
                    format!("a bitmap {place} that is not PNG or JPEG is not written"),
                ),
            },
            ShapeFill::Unsupported(kind) => (
                format!("{kind} {place}"),
                format!("the {place} is not written"),
            ),
        };
        self.plan.record(
            Some(self.number),
            &construct,
            DiagnosticAction::Omitted,
            FidelityImpact::Minor,
            &message,
        );
        None
    }

    fn bitmap(&mut self, fill: &BitmapFill) -> Option<String> {
        let part = self.plan.media_entry(&fill.media)?.part.clone();
        let relationship = match self.pictures_by_media.get(&fill.media) {
            Some(id) => id.clone(),
            None => {
                let target = format!("../{}", part.trim_start_matches("ppt/"));
                let id = self.relationship("image", &target, false);
                self.pictures_by_media
                    .insert(fill.media.clone(), id.clone());
                id
            }
        };
        let mode = match fill.mode {
            BitmapMode::Stretch => "<a:stretch><a:fillRect/></a:stretch>".to_owned(),
            BitmapMode::Tile(tile) => {
                let natural = self
                    .plan
                    .media_entry(&fill.media)
                    .and_then(|entry| natural_size_emu(&entry.media.bytes))
                    .unwrap_or((DEFAULT_TILE_EMU, DEFAULT_TILE_EMU));
                let scale = |extent: i64, natural: f64| {
                    ((extent as f64 / natural * FULL_TILE_SCALE).round() as i64).max(1)
                };
                format!(
                    "<a:tile tx=\"{}\" ty=\"{}\" sx=\"{}\" sy=\"{}\" flip=\"none\" algn=\"tl\"/>",
                    tile.offset_x_emu,
                    tile.offset_y_emu,
                    scale(tile.width_emu, natural.0),
                    scale(tile.height_emu, natural.1)
                )
            }
        };
        Some(format!(
            "<a:blipFill><a:blip r:embed=\"{relationship}\"/>{mode}</a:blipFill>"
        ))
    }

    fn claim_ids(&mut self, object: &SlideObject) {
        if let Some(id) = object.id.filter(|id| *id >= 2) {
            self.reserved.insert(id);
        }
        if let ObjectContent::Group(children) = &object.content {
            for child in children {
                self.claim_ids(child);
            }
        }
    }

    fn id(&mut self, wanted: Option<u32>) -> u32 {
        if let Some(id) = wanted.filter(|id| *id >= 2 && !self.used.contains(id)) {
            self.used.insert(id);
            return id;
        }
        while self.used.contains(&self.next_id) || self.reserved.contains(&self.next_id) {
            self.next_id += 1;
        }
        let id = self.next_id;
        self.used.insert(id);
        id
    }

    fn relationship(&mut self, kind: &str, target: &str, external: bool) -> String {
        let id = format!("rId{}", self.next_relationship);
        self.next_relationship += 1;
        push!(
            &mut self.relationships,
            "<Relationship Id=\"{id}\" Type=\"{RELATIONSHIPS}/{kind}\" Target=\"{}\"{}/>",
            xml_escape(target),
            if external {
                " TargetMode=\"External\""
            } else {
                ""
            }
        );
        id
    }

    fn slide_notes(&mut self, slide: &Slide) {
        let number = Some(self.number);
        for (present, construct, impact, message) in [
            (
                !slide.notes.is_empty(),
                "speaker notes",
                FidelityImpact::PartialContent,
                "speaker notes are not written",
            ),
            (
                slide.has_animation,
                "animation",
                FidelityImpact::Minor,
                "animations are not written",
            ),
            (
                slide.has_transition,
                "transition",
                FidelityImpact::Minor,
                "slide transitions are not written",
            ),
        ] {
            if present {
                self.plan.record(
                    number,
                    construct,
                    DiagnosticAction::Omitted,
                    impact,
                    message,
                );
            }
        }
    }

    fn object(&mut self, object: &SlideObject) -> Result<bool, PptxWriteError> {
        self.objects += 1;
        self.plan.objects += 1;
        if self.objects > self.plan.limits.objects_per_slide {
            return Err(PptxWriteError::refused(
                "limit-exceeded",
                "writer-plan",
                format!(
                    "slide {} has more than {} objects",
                    self.number, self.plan.limits.objects_per_slide
                ),
            ));
        }
        match &object.content {
            ObjectContent::Shape(shape) => {
                self.shape(object, shape);
                Ok(true)
            }
            ObjectContent::Picture(image) => Ok(self.picture(object, image)),
            ObjectContent::Table(table) => Ok(self.table(object, table)),
            ObjectContent::Group(children) => self.group(object, children).map(|()| true),
            ObjectContent::Unsupported(unsupported) => {
                self.plan.record(
                    Some(self.number),
                    unsupported.kind.token(),
                    DiagnosticAction::Omitted,
                    FidelityImpact::PartialContent,
                    "the object cannot be written and is left out",
                );
                Ok(false)
            }
        }
    }

    fn properties(&mut self, object: &SlideObject) -> (u32, String) {
        let id = self.id(object.id);
        (id, xml_escape(object.name.as_deref().unwrap_or_default()))
    }

    fn shape(&mut self, object: &SlideObject, shape: &ShapeContent) {
        let (id, name) = self.properties(object);
        let (token, custom_xml) = match &shape.geometry {
            ShapeGeometry::Preset(preset) => (preset_token(*preset), None),
            ShapeGeometry::Line => ("line", None),
            ShapeGeometry::Path(path) => ("custom", Some(custom(path))),
            ShapeGeometry::Unsupported(_) => {
                self.plan.record(
                    Some(self.number),
                    "preset geometry",
                    DiagnosticAction::Substituted,
                    FidelityImpact::Minor,
                    "a geometry outside the supported subset is written as a rectangle",
                );
                ("rect", None)
            }
        };
        let text_box = shape.text.is_some()
            && shape.placeholder.is_none()
            && token == "rect"
            && shape.fill == ShapeFill::None
            && shape.stroke.is_none();
        push!(
            &mut self.xml,
            "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvSpPr{}/><p:nvPr>",
            if text_box { " txBox=\"1\"" } else { "" }
        );
        if let Some(kind) = shape
            .placeholder
            .as_deref()
            .filter(|kind| PLACEHOLDER_TYPES.contains(kind))
        {
            push!(&mut self.xml, "<p:ph type=\"{kind}\"/>");
        }
        self.xml.push_str("</p:nvPr></p:nvSpPr><p:spPr>");
        self.transform("a:xfrm", &object.frame, false);
        match &custom_xml {
            Some(xml) => self.xml.push_str(xml),
            None => push!(
                &mut self.xml,
                "<a:prstGeom prst=\"{token}\"><a:avLst/></a:prstGeom>"
            ),
        }
        match self.fill(&shape.fill, "fill") {
            Some(fill) => self.xml.push_str(&fill),
            None => self.xml.push_str("<a:noFill/>"),
        }
        match &shape.stroke {
            None => self.xml.push_str("<a:ln><a:noFill/></a:ln>"),
            Some(stroke) => {
                self.xml.push_str("<a:ln");
                if let Some(width) = stroke.width_emu {
                    push!(&mut self.xml, " w=\"{}\"", width.clamp(0, MAX_LINE_EMU));
                }
                match stroke.color {
                    Some(rgb) => push!(&mut self.xml, ">{}</a:ln>", color(rgb)),
                    None => self.xml.push_str("/>"),
                }
            }
        }
        self.xml.push_str("</p:spPr>");
        if let Some(body) = &shape.text {
            self.xml.push_str("<p:txBody>");
            body_properties(&mut self.xml, body);
            self.xml.push_str("<a:lstStyle/>");
            let mut paragraphs = String::new();
            slide_paragraphs(&mut paragraphs, &body.paragraphs, &mut |target| {
                self.link(target)
            });
            if paragraphs.is_empty() {
                paragraphs.push_str("<a:p/>");
            }
            self.xml.push_str(&paragraphs);
            self.xml.push_str("</p:txBody>");
        }
        self.xml.push_str("</p:sp>");
    }

    fn link(&mut self, target: &str) -> Option<String> {
        let scheme = target
            .split_once(':')
            .map(|(scheme, _)| scheme.to_ascii_lowercase());
        if !matches!(scheme.as_deref(), Some("http" | "https" | "mailto")) {
            self.plan.record(
                Some(self.number),
                "hyperlink",
                DiagnosticAction::Omitted,
                FidelityImpact::Minor,
                "a link that is not http, https or mailto is not written",
            );
            return None;
        }
        if let Some(id) = self.links.get(target) {
            return Some(id.clone());
        }
        let id = self.relationship("hyperlink", target, true);
        self.links.insert(target.to_owned(), id.clone());
        Some(id)
    }

    fn picture(&mut self, object: &SlideObject, image: &Image) -> bool {
        let Some(part) = self
            .plan
            .media_entry(&image.media)
            .map(|entry| entry.part.clone())
        else {
            self.plan.record(
                Some(self.number),
                "picture format",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
                "a picture that is not PNG or JPEG is left out",
            );
            return false;
        };
        let (id, name) = self.properties(object);
        let relationship = match self.pictures_by_media.get(&image.media) {
            Some(id) => id.clone(),
            None => {
                let target = format!("../{}", part.trim_start_matches("ppt/"));
                let id = self.relationship("image", &target, false);
                self.pictures_by_media
                    .insert(image.media.clone(), id.clone());
                id
            }
        };
        push!(
            &mut self.xml,
            "<p:pic><p:nvPicPr><p:cNvPr id=\"{id}\" name=\"{name}\""
        );
        if let Some(text) = image.alt_text.as_deref().filter(|text| !text.is_empty()) {
            push!(&mut self.xml, " descr=\"{}\"", xml_escape(text));
        }
        if let Some(text) = image.description.as_deref().filter(|text| !text.is_empty()) {
            push!(&mut self.xml, " title=\"{}\"", xml_escape(text));
        }
        push!(
            &mut self.xml,
            "/><p:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed=\"{relationship}\"/>{}<a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>",
            object.detail.crop.map_or_else(String::new, |crop| format!(
                "<a:srcRect l=\"{}\" t=\"{}\" r=\"{}\" b=\"{}\"/>",
                crop.left_thousandths,
                crop.top_thousandths,
                crop.right_thousandths,
                crop.bottom_thousandths
            ))
        );
        let mut frame = object.frame;
        frame.flip_horizontal |= image.flip_horizontal;
        frame.flip_vertical |= image.flip_vertical;
        if frame.rotation_60000ths == 0 {
            frame.rotation_60000ths = i32::from(image.rotation_degrees) * 60_000;
        }
        self.transform("a:xfrm", &frame, false);
        self.xml
            .push_str("<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>");
        self.pictures += 1;
        true
    }

    fn table(&mut self, object: &SlideObject, table: &SimpleTable) -> bool {
        let columns = table
            .rows
            .iter()
            .map(|row| row.cells.len())
            .max()
            .unwrap_or(0);
        if table.rows.is_empty() || columns == 0 {
            self.plan.record(
                Some(self.number),
                "empty table",
                DiagnosticAction::Omitted,
                FidelityImpact::Minor,
                "a table without cells is left out",
            );
            return false;
        }
        let (id, name) = self.properties(object);
        push!(
            &mut self.xml,
            "<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvGraphicFramePr><a:graphicFrameLocks noGrp=\"1\"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr>"
        );
        let frame = ObjectFrame {
            rotation_60000ths: 0,
            flip_horizontal: false,
            flip_vertical: false,
            ..object.frame
        };
        self.transform("p:xfrm", &frame, false);
        let (column_width, row_height) =
            object
                .frame
                .bounds
                .map_or((DEFAULT_COLUMN_EMU, DEFAULT_ROW_EMU), |bounds| {
                    (
                        (bounds.width_emu / columns as i64).max(1),
                        (bounds.height_emu / table.rows.len() as i64).max(1),
                    )
                });
        push!(
            &mut self.xml,
            "<a:graphic><a:graphicData uri=\"{TABLE_URI}\"><a:tbl><a:tblPr/><a:tblGrid>"
        );
        let detail = object.detail.table.as_ref();
        let authored = |values: Option<&Vec<i64>>, index: usize, fallback: i64| {
            values
                .and_then(|values| values.get(index))
                .copied()
                .filter(|value| *value > 0)
                .unwrap_or(fallback)
        };
        for index in 0..columns {
            let width = authored(
                detail.map(|detail| &detail.column_widths_emu),
                index,
                column_width,
            );
            push!(&mut self.xml, "<a:gridCol w=\"{width}\"/>");
        }
        self.xml.push_str("</a:tblGrid>");
        for (row_index, row) in table.rows.iter().enumerate() {
            let height = authored(
                detail.map(|detail| &detail.row_heights_emu),
                row_index,
                row_height,
            );
            push!(&mut self.xml, "<a:tr h=\"{height}\">");
            for (column, cell) in row.cells.iter().enumerate() {
                match detail.and_then(|detail| detail.span_at(row_index, column)) {
                    Some(span) if (span.row, span.column) == (row_index, column) => push!(
                        &mut self.xml,
                        "<a:tc gridSpan=\"{}\" rowSpan=\"{}\">",
                        span.columns,
                        span.rows
                    ),
                    Some(span) => push!(
                        &mut self.xml,
                        "<a:tc{}{}>",
                        if column > span.column {
                            " hMerge=\"1\""
                        } else {
                            ""
                        },
                        if row_index > span.row {
                            " vMerge=\"1\""
                        } else {
                            ""
                        }
                    ),
                    None => self.xml.push_str("<a:tc>"),
                }
                if !cell.paragraphs.is_empty() {
                    self.xml.push_str("<a:txBody><a:bodyPr/><a:lstStyle/>");
                    let mut paragraphs = String::new();
                    for paragraph in &cell.paragraphs {
                        write_paragraph(
                            &mut paragraphs,
                            paragraph,
                            Extras::default(),
                            &mut |target| self.link(target),
                        );
                    }
                    self.xml.push_str(&paragraphs);
                    self.xml.push_str("</a:txBody>");
                }
                let fill = detail
                    .and_then(|detail| detail.cell_fills.get(row_index))
                    .and_then(|fills| fills.get(column))
                    .copied()
                    .flatten();
                let shaded = detail
                    .and_then(|detail| detail.cell_gradients.get(row_index))
                    .and_then(|gradients| gradients.get(column))
                    .and_then(Option::as_ref);
                let borders = detail
                    .and_then(|detail| detail.cell_borders.get(row_index))
                    .and_then(|borders| borders.get(column))
                    .map(cell_borders)
                    .unwrap_or_default();
                let paint = match (shaded, fill) {
                    (Some(fill), _) => gradient(fill),
                    (None, Some(rgb)) => color(rgb),
                    (None, None) => String::new(),
                };
                match format!("{borders}{paint}") {
                    properties if properties.is_empty() => self.xml.push_str("<a:tcPr/></a:tc>"),
                    properties => push!(&mut self.xml, "<a:tcPr>{properties}</a:tcPr></a:tc>"),
                }
            }
            self.xml.push_str("</a:tr>");
        }
        self.xml
            .push_str("</a:tbl></a:graphicData></a:graphic></p:graphicFrame>");
        true
    }

    fn group(
        &mut self,
        object: &SlideObject,
        children: &[SlideObject],
    ) -> Result<(), PptxWriteError> {
        let (id, name) = self.properties(object);
        push!(
            &mut self.xml,
            "<p:grpSp><p:nvGrpSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr>"
        );
        self.transform("a:xfrm", &object.frame, true);
        self.xml.push_str("</p:grpSpPr>");
        for child in children {
            self.object(child)?;
        }
        self.xml.push_str("</p:grpSp>");
        Ok(())
    }

    fn transform(&mut self, tag: &str, frame: &ObjectFrame, group: bool) {
        let Some(bounds) = frame.bounds else {
            return;
        };
        push!(&mut self.xml, "<{tag}");
        if frame.rotation_60000ths != 0 {
            push!(&mut self.xml, " rot=\"{}\"", frame.rotation_60000ths);
        }
        if frame.flip_horizontal {
            self.xml.push_str(" flipH=\"1\"");
        }
        if frame.flip_vertical {
            self.xml.push_str(" flipV=\"1\"");
        }
        let (width, height) = (bounds.width_emu.max(0), bounds.height_emu.max(0));
        push!(
            &mut self.xml,
            "><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{width}\" cy=\"{height}\"/>",
            bounds.x_emu,
            bounds.y_emu
        );
        if group {
            push!(
                &mut self.xml,
                "<a:chOff x=\"{}\" y=\"{}\"/><a:chExt cx=\"{width}\" cy=\"{height}\"/>",
                bounds.x_emu,
                bounds.y_emu
            );
        }
        push!(&mut self.xml, "</{tag}>");
    }
}

fn preset_token(preset: PresetGeometry) -> &'static str {
    match preset {
        PresetGeometry::Rectangle => "rect",
        PresetGeometry::RoundedRectangle => "roundRect",
        PresetGeometry::Ellipse => "ellipse",
        PresetGeometry::Triangle => "triangle",
        PresetGeometry::RightTriangle => "rtTriangle",
        PresetGeometry::Diamond => "diamond",
        PresetGeometry::Parallelogram => "parallelogram",
        PresetGeometry::Trapezoid => "trapezoid",
        PresetGeometry::Pentagon => "pentagon",
        PresetGeometry::Hexagon => "hexagon",
        PresetGeometry::Octagon => "octagon",
        PresetGeometry::Star5 => "star5",
        PresetGeometry::RightArrow => "rightArrow",
        PresetGeometry::LeftArrow => "leftArrow",
        PresetGeometry::UpArrow => "upArrow",
        PresetGeometry::DownArrow => "downArrow",
        PresetGeometry::Chevron => "chevron",
    }
}

fn cell_borders(borders: &CellBorders) -> String {
    [
        ("lnL", borders.left),
        ("lnR", borders.right),
        ("lnT", borders.top),
        ("lnB", borders.bottom),
    ]
    .into_iter()
    .map(|(tag, side)| match side {
        Some(stroke) => format!(
            "<a:{tag} w=\"{}\">{}</a:{tag}>",
            stroke.width_emu.unwrap_or(6_350),
            color(stroke.color.unwrap_or(RgbColor {
                red: 0,
                green: 0,
                blue: 0
            }))
        ),
        None => format!("<a:{tag} w=\"0\"><a:noFill/></a:{tag}>"),
    })
    .collect()
}
