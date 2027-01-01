use super::*;

pub(in super::super) const ONE_SECTION_DOCUMENT_XML_EVENTS: usize = 9;
pub(in super::super) const IMAGE_XML_EVENTS: usize = 35;
pub(in super::super) const PAGE_BREAK_XML_EVENTS: usize = 5;

pub(in super::super) fn document_relationship_count(document: &Document) -> usize {
    1 + document.media.len() + document.header_footers.len()
}

pub(in super::super) fn table_xml_events_outside_paragraphs(table: &SimpleTable) -> usize {
    let columns = table.rows.first().map_or(0, |row| row.cells.len());
    14 + 3 * usize::from(!table.rows.is_empty())
        + usize::from(table.list_level.is_some())
        + columns
        + table
            .rows
            .iter()
            .map(|row| 2 + 5 * row.cells.len())
            .sum::<usize>()
}

pub(in super::super) fn paragraph_xml_events(paragraph: &Paragraph) -> usize {
    let style = &paragraph.style;
    let properties = [
        style.name.is_some() || style.heading.is_some(),
        style.alignment != ParagraphAlignment::Start,
        style.direction == TextDirection::RightToLeft,
        paragraph.continues_item.is_some() && paragraph.list.is_none(),
    ]
    .into_iter()
    .filter(|&set| set)
    .count();
    let properties = if properties == 0 { 0 } else { properties + 2 };
    2 + properties + paragraph.runs.iter().map(run_xml_events).sum::<usize>()
}

fn run_xml_events(run: &Run) -> usize {
    let style = &run.style;
    let properties = [
        style.name.is_some() || run.link.is_some(),
        style.bold,
        style.bold,
        style.italic,
        style.italic,
        style.underline,
        style.strikethrough,
        style.font_family.is_some(),
        style.font_size_half_points.is_some(),
        style.color.is_some(),
        style.direction == Some(TextDirection::RightToLeft),
    ]
    .into_iter()
    .filter(|&set| set)
    .count();
    let properties = if properties == 0 && style.direction.is_none() {
        0
    } else {
        properties + 2
    };
    let link = if run.link.is_some() { 2 } else { 0 };
    2 + link + properties + text_xml_events(&run.text)
}

fn text_xml_events(text: &str) -> usize {
    let (mut events, mut segment, mut characters) = (0, false, false);
    for character in text.chars() {
        match character {
            '\t' | '\n' => {
                events += if segment { 3 } else { 1 };
                (segment, characters) = (false, false);
            }
            '&' | '<' | '>' | '"' | '\'' => {
                events += 1;
                (segment, characters) = (true, false);
            }
            _ => {
                events += usize::from(!characters);
                (segment, characters) = (true, true);
            }
        }
    }
    events + if segment { 2 } else { 0 }
}
