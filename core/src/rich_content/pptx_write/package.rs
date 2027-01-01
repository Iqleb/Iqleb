use super::plan::{Plan, DEFAULT_THEME_COLORS};
use super::{xml_escape, XML_DECLARATION};

pub(super) const APP_PROPERTIES: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Application>Iqleb</Application></Properties>";

pub(super) const DRAWING: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
pub(super) const RELATIONSHIPS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
pub(super) const PRESENTATION: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const PACKAGE_RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const CONTENT_TYPES: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const OFFICE_CONTENT: &str = "application/vnd.openxmlformats-officedocument";
const ID_BASE: u64 = 2_147_483_648;

pub(super) const EMPTY_GROUP: &str = "<p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>";

fn namespaces() -> String {
    format!("xmlns:a=\"{DRAWING}\" xmlns:r=\"{RELATIONSHIPS}\" xmlns:p=\"{PRESENTATION}\"")
}

pub(super) fn content_types(plan: &Plan<'_>) -> String {
    let mut xml = String::from(XML_DECLARATION);
    push!(&mut xml, "<Types xmlns=\"{CONTENT_TYPES}\">");
    xml.push_str("<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>");
    xml.push_str("<Default Extension=\"xml\" ContentType=\"application/xml\"/>");
    for extension in plan.media_extensions() {
        let kind = if extension == "png" {
            "image/png"
        } else {
            "image/jpeg"
        };
        push!(
            &mut xml,
            "<Default Extension=\"{extension}\" ContentType=\"{kind}\"/>"
        );
    }
    let overrides = |xml: &mut String, part: &str, kind: &str| {
        push!(
            xml,
            "<Override PartName=\"/{part}\" ContentType=\"{kind}\"/>"
        );
    };
    overrides(
        &mut xml,
        "ppt/presentation.xml",
        &format!("{OFFICE_CONTENT}.presentationml.presentation.main+xml"),
    );
    for index in 0..plan.masters.len() {
        let number = index + 1;
        overrides(
            &mut xml,
            &format!("ppt/slideMasters/slideMaster{number}.xml"),
            &format!("{OFFICE_CONTENT}.presentationml.slideMaster+xml"),
        );
        overrides(
            &mut xml,
            &format!("ppt/theme/theme{number}.xml"),
            &format!("{OFFICE_CONTENT}.theme+xml"),
        );
    }
    for layout in 1..=plan.layout_count() {
        overrides(
            &mut xml,
            &format!("ppt/slideLayouts/slideLayout{layout}.xml"),
            &format!("{OFFICE_CONTENT}.presentationml.slideLayout+xml"),
        );
    }
    for slide in 1..=plan.presentation.slides.len() {
        overrides(
            &mut xml,
            &format!("ppt/slides/slide{slide}.xml"),
            &format!("{OFFICE_CONTENT}.presentationml.slide+xml"),
        );
    }
    overrides(
        &mut xml,
        "docProps/core.xml",
        "application/vnd.openxmlformats-package.core-properties+xml",
    );
    overrides(
        &mut xml,
        "docProps/app.xml",
        &format!("{OFFICE_CONTENT}.extended-properties+xml"),
    );
    xml.push_str("</Types>");
    xml
}

pub(super) fn root_relationships() -> String {
    format!(
        "{XML_DECLARATION}<Relationships xmlns=\"{PACKAGE_RELATIONSHIPS}\"><Relationship Id=\"rId1\" Type=\"{RELATIONSHIPS}/officeDocument\" Target=\"ppt/presentation.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/><Relationship Id=\"rId3\" Type=\"{RELATIONSHIPS}/extended-properties\" Target=\"docProps/app.xml\"/></Relationships>"
    )
}

pub(super) fn core_properties(plan: &Plan<'_>) -> String {
    let metadata = &plan.presentation.metadata;
    let mut xml = String::from(XML_DECLARATION);
    xml.push_str("<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">");
    let mut text = |element: &str, value: Option<&str>| {
        if let Some(value) = value.filter(|value| !value.is_empty()) {
            push!(&mut xml, "<{element}>{}</{element}>", xml_escape(value));
        }
    };
    text("dc:title", metadata.title.as_deref());
    text("dc:subject", metadata.subject.as_deref());
    text("dc:creator", Some(metadata.authors.join("; ")).as_deref());
    text("cp:keywords", Some(metadata.keywords.join(", ")).as_deref());
    text("dc:description", metadata.description.as_deref());
    text("dc:language", metadata.language.as_deref());
    xml.push_str("</cp:coreProperties>");
    xml
}

pub(super) fn presentation(plan: &Plan<'_>) -> String {
    let masters = plan.masters.len();
    let mut xml = String::from(XML_DECLARATION);
    push!(&mut xml, "<p:presentation {}>", namespaces());
    xml.push_str("<p:sldMasterIdLst>");
    for index in 0..masters {
        push!(
            &mut xml,
            "<p:sldMasterId id=\"{}\" r:id=\"rId{}\"/>",
            ID_BASE + index as u64,
            index + 1
        );
    }
    xml.push_str("</p:sldMasterIdLst>");
    if !plan.presentation.slides.is_empty() {
        xml.push_str("<p:sldIdLst>");
        for index in 0..plan.presentation.slides.len() {
            push!(
                &mut xml,
                "<p:sldId id=\"{}\" r:id=\"rId{}\"/>",
                256 + index,
                masters + index + 1
            );
        }
        xml.push_str("</p:sldIdLst>");
    }
    push!(
        &mut xml,
        "<p:sldSz cx=\"{}\" cy=\"{}\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/></p:presentation>",
        plan.slide_size.width_emu,
        plan.slide_size.height_emu
    );
    xml
}

pub(super) fn presentation_relationships(plan: &Plan<'_>) -> String {
    let masters = plan.masters.len();
    let slides = plan.presentation.slides.len();
    let mut xml = String::from(XML_DECLARATION);
    push!(
        &mut xml,
        "<Relationships xmlns=\"{PACKAGE_RELATIONSHIPS}\">"
    );
    for index in 0..masters {
        push!(
            &mut xml,
            "<Relationship Id=\"rId{}\" Type=\"{RELATIONSHIPS}/slideMaster\" Target=\"slideMasters/slideMaster{}.xml\"/>",
            index + 1,
            index + 1
        );
    }
    for index in 0..slides {
        push!(
            &mut xml,
            "<Relationship Id=\"rId{}\" Type=\"{RELATIONSHIPS}/slide\" Target=\"slides/slide{}.xml\"/>",
            masters + index + 1,
            index + 1
        );
    }
    push!(
        &mut xml,
        "<Relationship Id=\"rId{}\" Type=\"{RELATIONSHIPS}/theme\" Target=\"theme/theme1.xml\"/></Relationships>",
        masters + slides + 1
    );
    xml
}

pub(super) fn master(plan: &Plan<'_>, index: usize) -> String {
    let master = &plan.masters[index];
    let masters = plan.masters.len();
    let mut xml = String::from(XML_DECLARATION);
    push!(&mut xml, "<p:sldMaster {}><p:cSld", namespaces());
    if let Some(name) = &master.name {
        push!(&mut xml, " name=\"{}\"", xml_escape(name));
    }
    xml.push_str("><p:spTree>");
    xml.push_str(EMPTY_GROUP);
    xml.push_str("</p:spTree></p:cSld><p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/><p:sldLayoutIdLst>");
    for layout in 0..master.layouts.len() {
        let global = plan.layout_number(index, layout);
        push!(
            &mut xml,
            "<p:sldLayoutId id=\"{}\" r:id=\"rId{}\"/>",
            ID_BASE + (masters + global - 1) as u64,
            layout + 1
        );
    }
    xml.push_str(
        "</p:sldLayoutIdLst><p:txStyles><p:titleStyle/><p:bodyStyle/><p:otherStyle/></p:txStyles></p:sldMaster>",
    );
    xml
}

pub(super) fn master_relationships(plan: &Plan<'_>, index: usize) -> String {
    let master = &plan.masters[index];
    let mut xml = String::from(XML_DECLARATION);
    push!(
        &mut xml,
        "<Relationships xmlns=\"{PACKAGE_RELATIONSHIPS}\">"
    );
    for layout in 0..master.layouts.len() {
        push!(
            &mut xml,
            "<Relationship Id=\"rId{}\" Type=\"{RELATIONSHIPS}/slideLayout\" Target=\"../slideLayouts/slideLayout{}.xml\"/>",
            layout + 1,
            plan.layout_number(index, layout)
        );
    }
    push!(
        &mut xml,
        "<Relationship Id=\"rId{}\" Type=\"{RELATIONSHIPS}/theme\" Target=\"../theme/theme{}.xml\"/></Relationships>",
        master.layouts.len() + 1,
        index + 1
    );
    xml
}

const LAYOUT_TYPES: [&str; 36] = [
    "title",
    "tx",
    "twoColTx",
    "tbl",
    "txAndChart",
    "chartAndTx",
    "dgm",
    "chart",
    "txAndClipArt",
    "clipArtAndTx",
    "titleOnly",
    "blank",
    "txAndObj",
    "objAndTx",
    "objOnly",
    "obj",
    "txAndMedia",
    "mediaAndTx",
    "objOverTx",
    "txOverObj",
    "txAndTwoObj",
    "twoObjAndTx",
    "twoObjOverTx",
    "fourObj",
    "vertTx",
    "clipArtAndVertTx",
    "vertTitleAndTx",
    "vertTitleAndTxOverChart",
    "twoObj",
    "objAndTwoObj",
    "twoObjAndObj",
    "cust",
    "secHead",
    "twoTxTwoObj",
    "objTx",
    "picTx",
];

pub(super) fn layout(plan: &Plan<'_>, master: usize, layout: usize) -> String {
    let layout = &plan.masters[master].layouts[layout];
    let mut xml = String::from(XML_DECLARATION);
    push!(&mut xml, "<p:sldLayout {}", namespaces());
    if let Some(kind) = layout
        .kind
        .as_deref()
        .filter(|kind| LAYOUT_TYPES.contains(kind))
    {
        push!(&mut xml, " type=\"{kind}\"");
    }
    xml.push_str("><p:cSld");
    if let Some(name) = &layout.name {
        push!(&mut xml, " name=\"{}\"", xml_escape(name));
    }
    xml.push_str("><p:spTree>");
    xml.push_str(EMPTY_GROUP);
    xml.push_str(
        "</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>",
    );
    xml
}

pub(super) fn layout_relationships(master_number: usize) -> String {
    format!(
        "{XML_DECLARATION}<Relationships xmlns=\"{PACKAGE_RELATIONSHIPS}\"><Relationship Id=\"rId1\" Type=\"{RELATIONSHIPS}/slideMaster\" Target=\"../slideMasters/slideMaster{master_number}.xml\"/></Relationships>"
    )
}

pub(super) fn theme(plan: &Plan<'_>, index: usize) -> String {
    let theme = &plan.masters[index].theme;
    let mut xml = String::from(XML_DECLARATION);
    push!(&mut xml, "<a:theme xmlns:a=\"{DRAWING}\"");
    if let Some(name) = &theme.name {
        push!(&mut xml, " name=\"{}\"", xml_escape(name));
    }
    xml.push_str("><a:themeElements><a:clrScheme name=\"Iqleb\">");
    for (name, default) in DEFAULT_THEME_COLORS {
        let [red, green, blue] = theme
            .colors
            .get(name)
            .map_or(default, |color| [color.red, color.green, color.blue]);
        push!(
            &mut xml,
            "<a:{name}><a:srgbClr val=\"{red:02X}{green:02X}{blue:02X}\"/></a:{name}>"
        );
    }
    xml.push_str("</a:clrScheme><a:fontScheme name=\"Iqleb\">");
    for (element, font) in [
        ("majorFont", &theme.major_font),
        ("minorFont", &theme.minor_font),
    ] {
        push!(
            &mut xml,
            "<a:{element}><a:latin typeface=\"{}\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:{element}>",
            xml_escape(font.as_deref().unwrap_or_default())
        );
    }
    xml.push_str("</a:fontScheme><a:fmtScheme name=\"Iqleb\">");
    let fill = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>";
    let line = "<a:ln w=\"6350\" cap=\"flat\" cmpd=\"sng\" algn=\"ctr\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill><a:prstDash val=\"solid\"/><a:miter lim=\"800000\"/></a:ln>";
    let effect = "<a:effectStyle><a:effectLst/></a:effectStyle>";
    push!(
        &mut xml,
        "<a:fillStyleLst>{fill}{fill}{fill}</a:fillStyleLst><a:lnStyleLst>{line}{line}{line}</a:lnStyleLst><a:effectStyleLst>{effect}{effect}{effect}</a:effectStyleLst><a:bgFillStyleLst>{fill}{fill}{fill}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"
    );
    xml
}
