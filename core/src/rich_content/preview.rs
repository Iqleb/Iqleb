use serde::Serialize;

use super::model::{
    Document, DocumentBlock, DocumentPage, DocumentPageContent, HeadingLevel, Image,
    PageElementContent, Paragraph, SimpleTable,
};

pub const MAX_PREVIEW_BLOCKS: usize = 80;
pub const MAX_PREVIEW_CHARS: usize = 16_000;
const MAX_PREVIEW_IMAGES: usize = 16;
const MAX_PREVIEW_IMAGE_CHARS: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub enum PreviewBlockKind {
    Heading,
    Paragraph,
    ListItem,
    Quote,
    Code,
    TableRow,
    ImagePage,
    Image,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct PreviewBlock {
    pub kind: PreviewBlockKind,
    pub level: Option<u8>,
    pub page: Option<u32>,
    pub text: String,
}

pub type PreviewRole = (PreviewBlockKind, Option<u8>);

type Blocks<'a> = Box<dyn Iterator<Item = PreviewBlock> + 'a>;

pub fn document_preview_cut(
    document: &Document,
    roles: &[PreviewRole],
) -> (Vec<PreviewBlock>, bool) {
    let flow = document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .enumerate()
        .flat_map(|(index, block)| flow_blocks(block, roles.get(index).copied()));
    bounded(flow.chain(document.pages.iter().flat_map(page_blocks)))
}

fn flow_blocks(block: &DocumentBlock, role: Option<PreviewRole>) -> Blocks<'_> {
    match block {
        DocumentBlock::Paragraph(paragraph) => {
            Box::new(paragraph_block(paragraph, role, None).into_iter())
        }
        DocumentBlock::Table(table) => table_rows(table, None),
        DocumentBlock::Image(image) => Box::new(image_block(image, None).into_iter()),
        DocumentBlock::PageBreak => Box::new(std::iter::empty()),
    }
}

fn image_block(image: &Image, page: Option<u32>) -> Option<PreviewBlock> {
    let text = image.alt_text.as_deref().or(image.description.as_deref())?;
    let text = text.trim();
    (!text.is_empty()).then(|| PreviewBlock {
        kind: PreviewBlockKind::Image,
        level: None,
        page,
        text: text.chars().take(MAX_PREVIEW_IMAGE_CHARS).collect(),
    })
}

fn page_blocks(page: &DocumentPage) -> Blocks<'_> {
    let number = Some(page.number);
    let elements = match &page.content {
        DocumentPageContent::Semantic(elements) => elements.as_slice(),
        DocumentPageContent::ImageFallback(_) => &[],
    };
    let blocks = move || {
        elements.iter().flat_map(move |element| -> Blocks<'_> {
            match &element.content {
                PageElementContent::Paragraph(paragraph) => {
                    Box::new(paragraph_block(paragraph, None, number).into_iter())
                }
                PageElementContent::Table(table) => table_rows(table, number),
                PageElementContent::Image(image) => {
                    Box::new(image_block(image, number).into_iter())
                }
            }
        })
    };
    if blocks().any(|block| block.kind != PreviewBlockKind::Image) {
        Box::new(blocks())
    } else {
        Box::new(std::iter::once(PreviewBlock {
            kind: PreviewBlockKind::ImagePage,
            level: None,
            page: number,
            text: String::new(),
        }))
    }
}

fn table_rows(table: &SimpleTable, page: Option<u32>) -> Blocks<'_> {
    Box::new(table.rows.iter().filter_map(move |row| {
        let cells: Vec<String> = row
            .cells
            .iter()
            .map(|cell| {
                cell.paragraphs
                    .iter()
                    .map(paragraph_text)
                    .filter(|text| !text.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect();
        cells
            .iter()
            .any(|cell| !cell.is_empty())
            .then(|| PreviewBlock {
                kind: PreviewBlockKind::TableRow,
                level: None,
                page,
                text: cells.join("\t"),
            })
    }))
}

fn paragraph_block(
    paragraph: &Paragraph,
    role: Option<PreviewRole>,
    page: Option<u32>,
) -> Option<PreviewBlock> {
    let text = paragraph_text(paragraph);
    if text.is_empty() {
        return None;
    }
    let (kind, level) = match (paragraph.style.heading, role) {
        (Some(heading), _) => (
            PreviewBlockKind::Heading,
            Some(HeadingLevel::number(heading)),
        ),
        (None, Some(role)) => role,
        (None, None) => (styled_kind(paragraph), None),
    };
    Some(PreviewBlock {
        kind,
        level,
        page,
        text,
    })
}

fn paragraph_text(paragraph: &Paragraph) -> String {
    let text: String = paragraph.runs.iter().map(|run| run.text.as_str()).collect();
    text.trim().to_owned()
}

fn styled_kind(paragraph: &Paragraph) -> PreviewBlockKind {
    let name = paragraph
        .style
        .name
        .as_deref()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let all_code = paragraph
        .runs
        .iter()
        .filter(|run| !run.text.trim().is_empty())
        .all(|run| run.style.name.as_deref() == Some("code"));
    if name.starts_with("list") {
        PreviewBlockKind::ListItem
    } else if name.contains("quote") {
        PreviewBlockKind::Quote
    } else if all_code || name.contains("code") || name.contains("preformatted") {
        PreviewBlockKind::Code
    } else {
        PreviewBlockKind::Paragraph
    }
}

fn bounded(blocks: impl Iterator<Item = PreviewBlock>) -> (Vec<PreviewBlock>, bool) {
    let mut preview = Vec::new();
    let mut chars = 0;
    let mut images = 0;
    let mut readable = 0;
    let mut blocks = blocks.fuse();
    while readable < MAX_PREVIEW_BLOCKS {
        let Some(mut block) = blocks.next() else {
            break;
        };
        if block.kind == PreviewBlockKind::Image {
            if images < MAX_PREVIEW_IMAGES {
                images += 1;
                preview.push(block);
            }
            continue;
        }
        readable += 1;
        let remaining = MAX_PREVIEW_CHARS - chars;
        let length = block.text.chars().count();
        if length > remaining {
            if let Some(text) = truncated(&block.text, remaining) {
                block.text = text;
                preview.push(block);
            }
            return (preview, true);
        }
        chars += length;
        preview.push(block);
    }
    let cut = blocks.any(|block| block.kind != PreviewBlockKind::Image);
    (preview, cut)
}

fn truncated(text: &str, limit: usize) -> Option<String> {
    let kept: String = text.chars().take(limit.checked_sub(1)?).collect();
    let kept = kept.trim_end();
    (!kept.is_empty()).then(|| format!("{kept}…"))
}

#[cfg(test)]
mod tests;
