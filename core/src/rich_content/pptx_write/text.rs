use super::super::{
    AutoFit, Bullet, GradientFill, GradientPathKind, GradientShape, HatchFill, Paragraph,
    ParagraphAlignment, ParagraphSpacing, RgbColor, Run, RunDetail, SlideParagraph, Spacing,
    TabAlignment, TabStop, TextAnchor, TextBody, TextDirection,
};
use super::xml_escape;

#[derive(Clone, Copy, Default)]
pub(super) struct Extras<'a> {
    pub level: u8,
    pub margin_left_emu: Option<i64>,
    pub indent_emu: Option<i64>,
    pub bullet: Option<&'a Bullet>,
    pub spacing: ParagraphSpacing,
    pub details: &'a [RunDetail],
    pub tabs: &'a [TabStop],
}

pub(super) fn color(rgb: RgbColor) -> String {
    format!(
        "<a:solidFill><a:srgbClr val=\"{:02X}{:02X}{:02X}\"/></a:solidFill>",
        rgb.red, rgb.green, rgb.blue
    )
}

pub(super) fn hatch(fill: &HatchFill) -> String {
    let bucket = ((fill.angle_tenths + 225) / 450) % 4;
    let preset = match (fill.crossed, bucket) {
        (true, 0 | 2) => "cross",
        (true, _) => "diagCross",
        (false, 0) => "ltHorz",
        (false, 1) => "ltUpDiag",
        (false, 2) => "ltVert",
        (false, _) => "ltDnDiag",
    };
    let channel = |rgb: RgbColor| format!("{:02X}{:02X}{:02X}", rgb.red, rgb.green, rgb.blue);
    let background = fill.background.map_or_else(
        || "<a:srgbClr val=\"FFFFFF\"><a:alpha val=\"0\"/></a:srgbClr>".to_owned(),
        |rgb| format!("<a:srgbClr val=\"{}\"/>", channel(rgb)),
    );
    format!(
        "<a:pattFill prst=\"{preset}\"><a:fgClr><a:srgbClr val=\"{}\"/></a:fgClr><a:bgClr>{background}</a:bgClr></a:pattFill>",
        channel(fill.color)
    )
}

pub(super) fn gradient(fill: &GradientFill) -> String {
    let stops: String = fill
        .stops
        .iter()
        .map(|stop| {
            format!(
                "<a:gs pos=\"{}\"><a:srgbClr val=\"{:02X}{:02X}{:02X}\"/></a:gs>",
                stop.position_thousandths, stop.color.red, stop.color.green, stop.color.blue
            )
        })
        .collect();
    let direction = match fill.shape {
        GradientShape::Linear { angle_60000ths } => {
            format!("<a:lin ang=\"{angle_60000ths}\" scaled=\"0\"/>")
        }
        GradientShape::Path { kind, focus } => format!(
            "<a:path path=\"{}\"><a:fillToRect l=\"{}\" t=\"{}\" r=\"{}\" b=\"{}\"/></a:path>",
            match kind {
                GradientPathKind::Circle => "circle",
                GradientPathKind::Rectangle => "rect",
                GradientPathKind::Shape => "shape",
            },
            focus.left_thousandths,
            focus.top_thousandths,
            focus.right_thousandths,
            focus.bottom_thousandths
        ),
    };
    format!("<a:gradFill rotWithShape=\"1\"><a:gsLst>{stops}</a:gsLst>{direction}</a:gradFill>")
}

pub(super) fn body_properties(xml: &mut String, body: &TextBody) {
    xml.push_str("<a:bodyPr wrap=\"square\" rtlCol=\"0\"");
    for (name, value) in [
        ("lIns", body.insets.left_emu),
        ("tIns", body.insets.top_emu),
        ("rIns", body.insets.right_emu),
        ("bIns", body.insets.bottom_emu),
    ] {
        if let Some(value) = value {
            push!(xml, " {name}=\"{value}\"");
        }
    }
    if body.rotation_60000ths > 0 {
        push!(xml, " rot=\"{}\"", body.rotation_60000ths);
    }
    if let Some(anchor) = body.anchor {
        let token = match anchor {
            TextAnchor::Top => "t",
            TextAnchor::Middle => "ctr",
            TextAnchor::Bottom => "b",
        };
        push!(xml, " anchor=\"{token}\"");
    }
    match body.autofit {
        AutoFit::Unspecified => xml.push_str("/>"),
        AutoFit::None => xml.push_str("><a:noAutofit/></a:bodyPr>"),
        AutoFit::ResizeShape => xml.push_str("><a:spAutoFit/></a:bodyPr>"),
        AutoFit::ShrinkText {
            font_scale_thousandths,
            line_spacing_reduction_thousandths,
        } => {
            xml.push_str("><a:normAutofit");
            if let Some(scale) = font_scale_thousandths {
                push!(xml, " fontScale=\"{scale}\"");
            }
            if let Some(reduction) = line_spacing_reduction_thousandths {
                push!(xml, " lnSpcReduction=\"{reduction}\"");
            }
            xml.push_str("/></a:bodyPr>");
        }
    }
}

fn spacing_element(xml: &mut String, tag: &str, spacing: Option<Spacing>) {
    match spacing {
        Some(Spacing::Percent { thousandths }) => {
            push!(xml, "<a:{tag}><a:spcPct val=\"{thousandths}\"/></a:{tag}>");
        }
        Some(Spacing::Points { hundredths }) => {
            push!(xml, "<a:{tag}><a:spcPts val=\"{hundredths}\"/></a:{tag}>");
        }
        None => {}
    }
}

pub(super) fn slide_paragraphs(
    xml: &mut String,
    paragraphs: &[SlideParagraph],
    links: &mut dyn FnMut(&str) -> Option<String>,
) {
    for paragraph in paragraphs {
        write_paragraph(
            xml,
            &paragraph.paragraph,
            Extras {
                level: paragraph.level,
                margin_left_emu: paragraph.margin_left_emu,
                indent_emu: paragraph.indent_emu,
                bullet: Some(&paragraph.bullet),
                spacing: paragraph.spacing,
                details: &paragraph.run_details,
                tabs: &paragraph.tab_stops,
            },
            links,
        );
    }
}

pub(super) fn write_paragraph(
    xml: &mut String,
    paragraph: &Paragraph,
    extras: Extras<'_>,
    links: &mut dyn FnMut(&str) -> Option<String>,
) {
    let right_to_left = paragraph.style.direction == TextDirection::RightToLeft;
    let alignment = match (paragraph.style.alignment, right_to_left) {
        (ParagraphAlignment::Center, _) => Some("ctr"),
        (ParagraphAlignment::Justify, _) => Some("just"),
        (ParagraphAlignment::End, false) | (ParagraphAlignment::Start, true) => Some("r"),
        (ParagraphAlignment::End, true) => Some("l"),
        (ParagraphAlignment::Start, false) => None,
    };
    xml.push_str("<a:p><a:pPr");
    if let Some(margin) = extras.margin_left_emu {
        push!(xml, " marL=\"{margin}\"");
    }
    if let Some(indent) = extras.indent_emu {
        push!(xml, " indent=\"{indent}\"");
    }
    if extras.level > 0 {
        push!(xml, " lvl=\"{}\"", extras.level.min(8));
    }
    if let Some(alignment) = alignment {
        push!(xml, " algn=\"{alignment}\"");
    }
    if right_to_left {
        xml.push_str(" rtl=\"1\"");
    }
    xml.push('>');
    spacing_element(xml, "lnSpc", extras.spacing.line);
    spacing_element(xml, "spcBef", extras.spacing.before);
    spacing_element(xml, "spcAft", extras.spacing.after);
    match extras.bullet {
        Some(Bullet::None) => xml.push_str("<a:buNone/>"),
        Some(Bullet::Character(marker)) => {
            push!(xml, "<a:buChar char=\"{}\"/>", xml_escape(marker));
        }
        Some(Bullet::AutoNumber { scheme, start_at }) => {
            push!(xml, "<a:buAutoNum type=\"{}\"", xml_escape(scheme));
            if *start_at != 1 {
                push!(xml, " startAt=\"{start_at}\"");
            }
            xml.push_str("/>");
        }
        None => {}
    }
    if !extras.tabs.is_empty() {
        xml.push_str("<a:tabLst>");
        for stop in extras.tabs {
            push!(
                xml,
                "<a:tab pos=\"{}\" algn=\"{}\"/>",
                stop.position_emu,
                tab_alignment(stop.alignment)
            );
        }
        xml.push_str("</a:tabLst>");
    }
    xml.push_str("</a:pPr>");
    for (index, run) in paragraph.runs.iter().enumerate() {
        write_run(xml, run, extras.details.get(index), links);
    }
    xml.push_str("</a:p>");
}

fn tab_alignment(alignment: TabAlignment) -> &'static str {
    match alignment {
        TabAlignment::Left => "l",
        TabAlignment::Center => "ctr",
        TabAlignment::Right => "r",
        TabAlignment::Decimal => "dec",
    }
}

fn write_run(
    xml: &mut String,
    run: &Run,
    detail: Option<&RunDetail>,
    links: &mut dyn FnMut(&str) -> Option<String>,
) {
    let mut properties = String::new();
    if let Some(language) = detail.and_then(|detail| detail.language.as_deref()) {
        push!(&mut properties, " lang=\"{}\"", xml_escape(language));
    }
    if let Some(size) = run.style.font_size_half_points {
        push!(&mut properties, " sz=\"{}\"", u32::from(size) * 50);
    }
    if let Some(baseline) = detail
        .map(|detail| detail.baseline_thousandths)
        .filter(|baseline| *baseline != 0)
    {
        push!(&mut properties, " baseline=\"{baseline}\"");
    }
    if run.style.bold {
        properties.push_str(" b=\"1\"");
    }
    if run.style.italic {
        properties.push_str(" i=\"1\"");
    }
    if run.style.underline {
        properties.push_str(" u=\"sng\"");
    }
    if run.style.strikethrough {
        properties.push_str(" strike=\"sngStrike\"");
    }
    let mut children = String::new();
    if let Some(rgb) = run.style.color {
        children.push_str(&color(rgb));
    }
    if let Some(font) = &run.style.font_family {
        push!(
            &mut children,
            "<a:latin typeface=\"{}\"/>",
            xml_escape(font)
        );
    }
    if let Some(font) = detail.and_then(|detail| detail.east_asian_font.as_deref()) {
        push!(&mut children, "<a:ea typeface=\"{}\"/>", xml_escape(font));
    }
    if let Some(font) = detail.and_then(|detail| detail.complex_script_font.as_deref()) {
        push!(&mut children, "<a:cs typeface=\"{}\"/>", xml_escape(font));
    }
    if let Some(id) = run.link.as_ref().and_then(|link| links(&link.target)) {
        push!(&mut children, "<a:hlinkClick r:id=\"{id}\"/>");
    }
    let rpr = |tag: &str| {
        if children.is_empty() {
            format!("<a:{tag}{properties}/>")
        } else {
            format!("<a:{tag}{properties}>{children}</a:{tag}>")
        }
    };
    if run.text == "\n" {
        if properties.is_empty() && children.is_empty() {
            xml.push_str("<a:br/>");
        } else {
            push!(xml, "<a:br>{}</a:br>", rpr("rPr"));
        }
    } else {
        push!(
            xml,
            "<a:r>{}<a:t>{}</a:t></a:r>",
            rpr("rPr"),
            xml_escape(&run.text)
        );
    }
}
