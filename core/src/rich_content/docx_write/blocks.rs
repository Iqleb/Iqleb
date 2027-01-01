use super::numbering::{item_text_indent, ListRef};
use super::plan::MediaPart;
use super::styles::StyleCatalog;
use super::*;

pub(super) fn push_paragraph(
    xml: &mut String,
    paragraph: &Paragraph,
    list: Option<ListRef>,
    styles: &StyleCatalog,
    hyperlinks: &BTreeMap<String, String>,
    control: &WorkControl,
) -> Result<(), DocxWriteError> {
    xml.push_str("<w:p>");
    let paragraph_style = styles.paragraph_id(&paragraph.style)?;
    let continuation_indent = continuation_indent(paragraph, list.is_some());
    if paragraph_style.is_some()
        || list.is_some()
        || continuation_indent.is_some()
        || paragraph.style.alignment != ParagraphAlignment::Start
        || paragraph.style.direction != TextDirection::LeftToRight
    {
        xml.push_str("<w:pPr>");
        if let Some(style) = paragraph_style {
            push!(xml, "<w:pStyle w:val=\"{style}\"/>");
        }
        if let Some(list) = list {
            push!(
                xml,
                "<w:numPr><w:ilvl w:val=\"{}\"/><w:numId w:val=\"{}\"/></w:numPr>",
                list.level,
                list.num_id
            );
        }
        if let Some(indent) = continuation_indent {
            push!(xml, "<w:ind w:left=\"{indent}\"/>");
        }
        match paragraph.style.alignment {
            ParagraphAlignment::Start => {}
            ParagraphAlignment::Center => xml.push_str("<w:jc w:val=\"center\"/>"),
            ParagraphAlignment::End => xml.push_str("<w:jc w:val=\"end\"/>"),
            ParagraphAlignment::Justify => xml.push_str("<w:jc w:val=\"both\"/>"),
        }
        if paragraph.style.direction == TextDirection::RightToLeft {
            xml.push_str("<w:bidi/>");
        }
        xml.push_str("</w:pPr>");
    }
    for run in &paragraph.runs {
        control.checkpoint().map_err(map_safety)?;
        if let Some(link) = &run.link {
            if let Some(anchor) = link.target.strip_prefix('#') {
                push!(xml, "<w:hyperlink w:anchor=\"{}\"", xml_escape(anchor));
            } else {
                let relationship_id = hyperlinks.get(&link.target).ok_or_else(|| {
                    internal_error("body hyperlink relationship assignment is missing")
                })?;
                push!(xml, "<w:hyperlink r:id=\"{relationship_id}\"");
            }
            if let Some(title) = &link.title {
                push!(xml, " w:tooltip=\"{}\"", xml_escape(title));
            }
            xml.push('>');
            push_run(xml, run, styles)?;
            xml.push_str("</w:hyperlink>");
        } else {
            push_run(xml, run, styles)?;
        }
    }
    xml.push_str("</w:p>");
    Ok(())
}

pub(super) fn continuation_indent(paragraph: &Paragraph, in_list: bool) -> Option<u32> {
    paragraph
        .continues_item
        .filter(|_| !in_list)
        .map(item_text_indent)
}

fn push_run(xml: &mut String, run: &Run, styles: &StyleCatalog) -> Result<(), DocxWriteError> {
    xml.push_str("<w:r>");
    let char_style = styles
        .character_id(&run.style)?
        .or(run.link.as_ref().map(|_| "Hyperlink"));
    if char_style.is_some()
        || run.style.bold
        || run.style.italic
        || run.style.underline
        || run.style.strikethrough
        || run.style.font_family.is_some()
        || run.style.font_size_half_points.is_some()
        || run.style.color.is_some()
        || run.style.direction.is_some()
    {
        xml.push_str("<w:rPr>");
        if let Some(style) = char_style {
            push!(xml, "<w:rStyle w:val=\"{style}\"/>");
        }
        if run.style.bold {
            xml.push_str("<w:b/><w:bCs/>");
        }
        if run.style.italic {
            xml.push_str("<w:i/><w:iCs/>");
        }
        if run.style.underline {
            xml.push_str("<w:u w:val=\"single\"/>");
        }
        if run.style.strikethrough {
            xml.push_str("<w:strike/>");
        }
        if let Some(font) = &run.style.font_family {
            let escaped = xml_escape(font);
            push!(
                xml,
                "<w:rFonts w:ascii=\"{escaped}\" w:hAnsi=\"{escaped}\" w:cs=\"{escaped}\"/>"
            );
        }
        if let Some(size) = run.style.font_size_half_points {
            push!(xml, "<w:sz w:val=\"{size}\"/>");
        }
        if let Some(color) = run.style.color {
            push!(
                xml,
                "<w:color w:val=\"{:02X}{:02X}{:02X}\"/>",
                color.red,
                color.green,
                color.blue
            );
        }
        if run.style.direction == Some(TextDirection::RightToLeft) {
            xml.push_str("<w:rtl/>");
        }
        xml.push_str("</w:rPr>");
    }
    push_run_text(xml, &run.text);
    xml.push_str("</w:r>");
    Ok(())
}

fn push_run_text(xml: &mut String, text: &str) {
    let mut segment = String::new();
    let flush = |xml: &mut String, segment: &mut String| {
        if segment.is_empty() {
            return;
        }
        let preserves_space = segment.chars().next().is_some_and(char::is_whitespace)
            || segment.chars().next_back().is_some_and(char::is_whitespace);
        if preserves_space {
            push!(
                xml,
                "<w:t xml:space=\"preserve\">{}</w:t>",
                xml_escape(segment)
            );
        } else {
            push!(xml, "<w:t>{}</w:t>", xml_escape(segment));
        }
        segment.clear();
    };
    for character in text.chars() {
        match character {
            '\t' => {
                flush(xml, &mut segment);
                xml.push_str("<w:tab/>");
            }
            '\n' => {
                flush(xml, &mut segment);
                xml.push_str("<w:br/>");
            }
            _ => segment.push(character),
        }
    }
    flush(xml, &mut segment);
}

pub(super) fn push_table(
    xml: &mut String,
    table: &SimpleTable,
    page: Page,
    styles: &StyleCatalog,
    hyperlinks: &BTreeMap<String, String>,
    control: &WorkControl,
) -> Result<(), DocxWriteError> {
    let columns = table.rows.first().map(|row| row.cells.len()).unwrap_or(0);
    let indent = table
        .list_level
        .map_or(0, |level| i64::from(item_text_indent(level)));
    let total = page.text_width() - indent;
    let share = (total / columns.max(1) as i64).max(1);
    let column_width = |index: usize| {
        if index + 1 == columns {
            (total - share * index as i64).max(1)
        } else {
            share
        }
    };
    let indent_xml = if indent > 0 {
        format!("<w:tblInd w:w=\"{indent}\" w:type=\"dxa\"/>")
    } else {
        String::new()
    };
    let visual_xml = if table.direction == TextDirection::RightToLeft {
        "<w:bidiVisual/>"
    } else {
        ""
    };
    let margin = (share / 4).min(DEFAULT_CELL_MARGIN_TWIPS);
    push!(xml, "<w:tbl><w:tblPr><w:tblStyle w:val=\"TableGrid\"/>{}<w:tblW w:w=\"{total}\" w:type=\"dxa\"/>{}<w:tblLayout w:type=\"fixed\"/><w:tblCellMar><w:left w:w=\"{margin}\" w:type=\"dxa\"/><w:right w:w=\"{margin}\" w:type=\"dxa\"/></w:tblCellMar><w:tblLook w:val=\"0420\" w:firstRow=\"1\" w:lastRow=\"0\" w:firstColumn=\"0\" w:lastColumn=\"0\" w:noHBand=\"0\" w:noVBand=\"1\"/></w:tblPr><w:tblGrid>", visual_xml, indent_xml);
    for index in 0..columns {
        push!(xml, "<w:gridCol w:w=\"{}\"/>", column_width(index));
    }
    xml.push_str("</w:tblGrid>");
    for (position, row) in table.rows.iter().enumerate() {
        control.checkpoint().map_err(map_safety)?;
        xml.push_str(if position == 0 {
            "<w:tr><w:trPr><w:tblHeader/></w:trPr>"
        } else {
            "<w:tr>"
        });
        for (index, cell) in row.cells.iter().enumerate() {
            control.checkpoint().map_err(map_safety)?;
            push_cell(xml, cell, column_width(index), styles, hyperlinks, control)?;
        }
        xml.push_str("</w:tr>");
    }
    xml.push_str("</w:tbl>");
    Ok(())
}

fn push_cell(
    xml: &mut String,
    cell: &TableCell,
    width: i64,
    styles: &StyleCatalog,
    hyperlinks: &BTreeMap<String, String>,
    control: &WorkControl,
) -> Result<(), DocxWriteError> {
    push!(
        xml,
        "<w:tc><w:tcPr><w:tcW w:w=\"{width}\" w:type=\"dxa\"/></w:tcPr>"
    );
    for paragraph in &cell.paragraphs {
        control.checkpoint().map_err(map_safety)?;
        push_paragraph(xml, paragraph, None, styles, hyperlinks, control)?;
    }
    if cell.paragraphs.is_empty() {
        xml.push_str("<w:p/>");
    }
    xml.push_str("</w:tc>");
    Ok(())
}

pub(super) fn push_image(
    xml: &mut String,
    image: &Image,
    part: &MediaPart<'_>,
    number: usize,
    page: Page,
) -> Result<(), DocxWriteError> {
    let size = image.size.ok_or_else(|| {
        unsupported(
            "image dimensions",
            "every DOCX image needs positive EMU dimensions",
        )
    })?;
    let widest = page.text_width() * EMU_PER_TWIP;
    let text_height = (page.height - 2 * PAGE_MARGIN_TWIPS) * EMU_PER_TWIP;
    let below_label = text_height - ROTATED_LABEL_EMU;
    let (widest, tallest) = match image.rotation_degrees {
        0 => (widest, text_height),
        90 | 270 => (widest.min(below_label), widest.min(below_label)),
        _ => (widest, below_label),
    };
    let (width, height) = if size.width_emu > widest || size.height_emu > tallest {
        let (wide, tall) = (i128::from(widest), i128::from(tallest));
        let (fw, fh) = (i128::from(size.width_emu), i128::from(size.height_emu));
        let (scaled_width, scaled_height) = if fw * tall > fh * wide {
            (wide, fh * wide / fw)
        } else {
            (fw * tall / fh, tall)
        };
        (
            i64::try_from(scaled_width).unwrap_or(size.width_emu).max(1),
            i64::try_from(scaled_height)
                .unwrap_or(size.height_emu)
                .max(1),
        )
    } else {
        (size.width_emu, size.height_emu)
    };
    let alt = image.alt_text.as_deref().unwrap_or("");
    let description = image.description.as_deref().unwrap_or("");
    let flip_h = if image.flip_horizontal {
        " flipH=\"1\""
    } else {
        ""
    };
    let flip_v = if image.flip_vertical {
        " flipV=\"1\""
    } else {
        ""
    };
    let rot = match image.rotation_degrees {
        0 => String::new(),
        degrees => format!(" rot=\"{}\"", u32::from(degrees) * 60_000),
    };
    push!(xml, "<w:p><w:r><w:drawing><wp:inline><wp:extent cx=\"{}\" cy=\"{}\"/><wp:docPr id=\"{number}\" name=\"Image {number}\" descr=\"{}\" title=\"{}\"/><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic><pic:nvPicPr><pic:cNvPr id=\"{number}\" name=\"Image {number}\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"{}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm{}{}{}><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>", width, height, xml_escape(alt), xml_escape(description), part.relationship_id, rot, flip_h, flip_v, width, height);
    Ok(())
}
