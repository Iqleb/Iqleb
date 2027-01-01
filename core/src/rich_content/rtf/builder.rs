use std::collections::BTreeMap;
use std::mem::size_of;

use super::{
    RtfReadError, MAX_BLOCKS, MAX_CELLS, MAX_LIST_LEVEL, MAX_RUNS, MAX_TEXT_BYTES, MEMORY_STAGE,
};
use crate::read::guard::Budget;
use crate::rich_content::docx::numbering::format_list_number;
use crate::rich_content::{
    DocumentBlock, HeadingLevel, Link, ListItem, Paragraph, ParagraphAlignment, ParagraphStyle,
    Run, SimpleTable, TableCell, TableRow, TextDirection, TextStyle,
};

const TEXT_GROWTH: usize = 3;
const HEAP_CHUNK: usize = 32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Alignment {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ListFormat {
    Bullet,
    Number(&'static str),
}

#[derive(Clone, Debug, Default)]
pub(super) struct ParagraphProps {
    pub alignment: Alignment,
    pub right_to_left: bool,
    pub outline: Option<u8>,
    pub style: Option<i32>,
    pub in_table: bool,
    pub list_override: Option<i32>,
    pub list_level: u8,
    pub legacy_list: Option<ListFormat>,
    pub legacy_start: Option<u32>,
}

#[cfg(test)]
thread_local! {
    static LIST_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ListLevel {
    pub format: Option<ListFormat>,
    pub start: u32,
}

#[derive(Default)]
pub(super) struct ListOverride {
    pub list: i32,
    pub starts: Vec<Option<u32>>,
}

#[derive(Clone, Copy)]
struct Counted {
    start: u32,
    last: u32,
}

#[derive(Default)]
pub(super) struct Lists {
    pub definitions: BTreeMap<i32, Vec<ListLevel>>,
    pub overrides: BTreeMap<i32, ListOverride>,
    counters: BTreeMap<i32, [Option<Counted>; MAX_LIST_LEVEL as usize + 1]>,
}

impl Lists {
    fn kind(&self, props: &ParagraphProps) -> Option<(i32, ListFormat, u32)> {
        let level = props.list_level.min(MAX_LIST_LEVEL);
        match (props.list_override, props.legacy_list) {
            (Some(ls), _) => {
                let level = usize::from(level);
                let replaced = self.overrides.get(&ls);
                let list = replaced.map_or(ls, |replaced| replaced.list);
                let defined = self
                    .definitions
                    .get(&list)
                    .and_then(|levels| levels.get(level));
                let format = defined.map_or(Some(ListFormat::Bullet), |level| level.format)?;
                let start = replaced
                    .and_then(|replaced| *replaced.starts.get(level)?)
                    .or(defined.map(|level| level.start));
                Some((ls, format, start.unwrap_or(1)))
            }
            (None, Some(format)) => Some((-1, format, props.legacy_start.unwrap_or(1))),
            (None, None) => None,
        }
    }

    fn item(&mut self, props: &ParagraphProps) -> Option<ListItem> {
        let level = props.list_level.min(MAX_LIST_LEVEL);
        let (key, format, start) = self.kind(props)?;
        let ListFormat::Number(format) = format else {
            return Some(ListItem {
                level,
                number: None,
                marker: "\u{2022}".to_owned(),
            });
        };
        let counters = self.counters.entry(key).or_default();
        let (own, deeper) = counters[usize::from(level)..].split_at_mut(1);
        #[cfg(test)]
        LIST_STEPS.with(|steps| steps.set(steps.get() + 1 + deeper.len()));
        deeper.fill(None);
        let number = own[0]
            .filter(|counted| counted.start == start)
            .map_or(start, |counted| counted.last + 1);
        own[0] = Some(Counted {
            start,
            last: number,
        });
        let marker = format_list_number(number, format).unwrap_or_else(|| number.to_string());
        Some(ListItem {
            level,
            number: Some(number),
            marker: format!("{marker}."),
        })
    }
}

pub(super) struct Builder<'a> {
    budget: &'a Budget,
    pub blocks: Vec<DocumentBlock>,
    pub props: ParagraphProps,
    pub lists: Lists,
    pub heading_styles: BTreeMap<i32, u8>,
    pub resumed: bool,
    runs: Vec<Run>,
    queued: Vec<DocumentBlock>,
    rows: Vec<TableRow>,
    row: Vec<TableCell>,
    cell: Vec<Paragraph>,
    text_bytes: usize,
    run_count: usize,
    block_count: usize,
    cell_count: usize,
}

fn charge(
    counter: &mut usize,
    amount: usize,
    limit: usize,
    resource: &'static str,
) -> Result<(), RtfReadError> {
    *counter = counter.saturating_add(amount);
    if *counter > limit {
        return Err(RtfReadError::LimitExceeded { resource, limit });
    }
    Ok(())
}

pub(super) fn growth<T>(list: &Vec<T>) -> usize {
    if list.len() < list.capacity() {
        return 0;
    }
    list.len().max(4) * size_of::<T>()
}

pub(super) fn heap_bytes(text: &str) -> usize {
    text.len() + HEAP_CHUNK
}

fn heading(level: u8) -> Option<HeadingLevel> {
    Some(match level {
        1 => HeadingLevel::Level1,
        2 => HeadingLevel::Level2,
        3 => HeadingLevel::Level3,
        4 => HeadingLevel::Level4,
        5 => HeadingLevel::Level5,
        6 => HeadingLevel::Level6,
        _ => return None,
    })
}

impl<'a> Builder<'a> {
    pub(super) fn new(budget: &'a Budget) -> Self {
        Self {
            budget,
            blocks: Vec::new(),
            props: ParagraphProps::default(),
            lists: Lists::default(),
            heading_styles: BTreeMap::new(),
            resumed: false,
            runs: Vec::new(),
            queued: Vec::new(),
            rows: Vec::new(),
            row: Vec::new(),
            cell: Vec::new(),
            text_bytes: 0,
            run_count: 0,
            block_count: 0,
            cell_count: 0,
        }
    }

    pub(super) fn hold(&self, bytes: usize) -> Result<(), RtfReadError> {
        let needed = self.budget.used().saturating_add(bytes as u64);
        self.budget
            .keep(MEMORY_STAGE, bytes as u64)
            .map_err(|_| RtfReadError::NeedsMemory { needed })
    }

    pub(super) fn push_text(
        &mut self,
        text: &str,
        style: &TextStyle,
        link: Option<&Link>,
    ) -> Result<(), RtfReadError> {
        charge(
            &mut self.text_bytes,
            text.len(),
            MAX_TEXT_BYTES,
            "text bytes",
        )?;
        self.hold(text.len() * TEXT_GROWTH)?;
        if let Some(last) = self.runs.last_mut() {
            if last.style == *style && last.link.as_ref() == link {
                last.text.push_str(text);
                return Ok(());
            }
        }
        charge(&mut self.run_count, 1, MAX_RUNS, "text runs")?;
        self.hold(
            growth(&self.runs) + HEAP_CHUNK + link.map_or(0, |link| heap_bytes(&link.target)),
        )?;
        self.runs.push(Run {
            text: text.to_owned(),
            style: style.clone(),
            link: link.cloned(),
            image: None,
        });
        Ok(())
    }

    pub(super) fn in_cell(&self) -> bool {
        self.props.in_table
    }

    pub(super) fn queue_block(&mut self, block: DocumentBlock) {
        self.queued.push(block);
    }

    fn paragraph(&mut self) -> Result<Paragraph, RtfReadError> {
        self.hold(HEAP_CHUNK)?;
        let outline = self.props.outline.map(|level| level + 1).or_else(|| {
            self.props
                .style
                .and_then(|id| self.heading_styles.get(&id).copied())
        });
        let direction = if self.props.right_to_left {
            TextDirection::RightToLeft
        } else {
            TextDirection::LeftToRight
        };
        let alignment = match (self.props.alignment, self.props.right_to_left) {
            (Alignment::Center, _) => ParagraphAlignment::Center,
            (Alignment::Justify, _) => ParagraphAlignment::Justify,
            (Alignment::Left, false) | (Alignment::Right, true) => ParagraphAlignment::Start,
            (Alignment::Right, false) | (Alignment::Left, true) => ParagraphAlignment::End,
        };
        let heading = outline.and_then(heading).filter(|_| !self.resumed);
        let mut runs = std::mem::take(&mut self.runs);
        if heading.is_some() {
            runs.iter_mut().for_each(|run| run.style.bold = false);
        }
        let (list, continues_item) = if self.resumed {
            let level = self.props.list_level.min(MAX_LIST_LEVEL);
            (None, self.lists.kind(&self.props).map(|_| level))
        } else {
            (self.lists.item(&self.props), None)
        };
        Ok(Paragraph {
            style: ParagraphStyle {
                name: None,
                heading,
                alignment,
                direction,
            },
            runs,
            list,
            continues_item,
        })
    }

    pub(super) fn interrupt_paragraph(&mut self) -> Result<bool, RtfReadError> {
        let resumed = self.resumed || !self.runs.is_empty();
        self.finish_paragraph(false)?;
        Ok(resumed)
    }

    pub(super) fn finish_paragraph(&mut self, force: bool) -> Result<(), RtfReadError> {
        if self.runs.is_empty() && !force {
            self.resumed = false;
            return Ok(());
        }
        if self.runs.is_empty() && self.resumed {
            self.resumed = false;
            if self.props.in_table {
                return Ok(());
            }
            self.flush_table()?;
            return self.release_queued();
        }
        let paragraph = self.paragraph()?;
        self.resumed = false;
        if self.props.in_table {
            self.hold(growth(&self.cell))?;
            self.cell.push(paragraph);
            return Ok(());
        }
        self.flush_table()?;
        charge(&mut self.block_count, 1, MAX_BLOCKS, "paragraphs")?;
        self.push_block(DocumentBlock::Paragraph(paragraph))?;
        self.release_queued()
    }

    pub(super) fn page_break(&mut self) -> Result<(), RtfReadError> {
        let resumed = self.resumed;
        self.finish_paragraph(false)?;
        self.resumed = resumed;
        charge(&mut self.block_count, 1, MAX_BLOCKS, "paragraphs")?;
        self.push_block(DocumentBlock::PageBreak)
    }

    fn push_block(&mut self, block: DocumentBlock) -> Result<(), RtfReadError> {
        self.hold(growth(&self.blocks))?;
        self.blocks.push(block);
        Ok(())
    }

    fn release_queued(&mut self) -> Result<(), RtfReadError> {
        let queued = std::mem::take(&mut self.queued);
        charge(
            &mut self.block_count,
            queued.len(),
            MAX_BLOCKS,
            "paragraphs",
        )?;
        queued
            .into_iter()
            .try_for_each(|block| self.push_block(block))
    }

    pub(super) fn end_cell(&mut self) -> Result<(), RtfReadError> {
        if !self.runs.is_empty() || self.cell.is_empty() {
            let paragraph = self.paragraph()?;
            self.hold(growth(&self.cell))?;
            self.cell.push(paragraph);
        }
        self.resumed = false;
        charge(&mut self.cell_count, 1, MAX_CELLS, "table cells")?;
        self.hold(growth(&self.row))?;
        self.row.push(TableCell {
            paragraphs: std::mem::take(&mut self.cell),
        });
        Ok(())
    }

    pub(super) fn end_row(&mut self) -> Result<(), RtfReadError> {
        if !self.row.is_empty() {
            self.hold(growth(&self.rows))?;
            self.rows.push(TableRow {
                cells: std::mem::take(&mut self.row),
            });
        }
        Ok(())
    }

    fn flush_table(&mut self) -> Result<(), RtfReadError> {
        self.end_row()?;
        if self.rows.is_empty() {
            return Ok(());
        }
        let width = self
            .rows
            .iter()
            .map(|row| row.cells.len())
            .max()
            .unwrap_or(0);
        let mut rows = std::mem::take(&mut self.rows);
        for row in &mut rows {
            let missing = width - row.cells.len();
            charge(&mut self.cell_count, missing, MAX_CELLS, "table cells")?;
            for _ in 0..missing {
                self.hold(growth(&row.cells) + size_of::<Paragraph>())?;
                row.cells.push(TableCell {
                    paragraphs: vec![Paragraph::default()],
                });
            }
        }
        charge(&mut self.block_count, 1, MAX_BLOCKS, "paragraphs")?;
        let table = DocumentBlock::Table(SimpleTable {
            rows,
            ..SimpleTable::default()
        });
        self.push_block(table)
    }

    pub(super) fn finish(mut self) -> Result<Vec<DocumentBlock>, RtfReadError> {
        self.props.in_table = false;
        self.finish_paragraph(false)?;
        self.flush_table()?;
        self.release_queued()?;
        Ok(self.blocks)
    }
}

#[cfg(test)]
mod list_tests;
