use quick_xml::events::Event;

use super::limits::reject_if_cell_exceeds_batch;
use super::ods::{Attributes, OdsScanError, OdsSheetExtent};
use super::{charge_ods, OdsLoad};
use crate::read::guard::Budget;
use crate::{IqlebError, SheetMeasure};

#[derive(Default)]
pub(super) struct OdsSheetText {
    pub(super) bytes: u64,
    pub(super) largest: u64,
    pub(super) strings: u64,
    pub(super) formulas: u64,
}

impl OdsSheetText {
    fn add(&mut self, part: &Self, repeat: u64) {
        self.bytes = self.bytes.saturating_add(part.bytes.saturating_mul(repeat));
        self.largest = self.largest.max(part.largest);
        self.strings = self
            .strings
            .saturating_add(part.strings.saturating_mul(repeat));
        self.formulas = self
            .formulas
            .saturating_add(part.formulas.saturating_mul(repeat));
    }
}

pub(super) fn check_ods_text(
    sheets: &[OdsSheetExtent],
    texts: Vec<OdsSheetText>,
    budget: &Budget,
    memory_budget: u64,
) -> Result<(), IqlebError> {
    let path = budget.path();
    let mut held = Vec::new();
    let (mut cells, mut largest) = (0_u64, 0_u64);
    for ((name, (rows, columns)), text) in sheets.iter().zip(texts) {
        let load = OdsLoad {
            cells: rows.saturating_mul(*columns),
            strings: text.strings,
            formulas: text.formulas,
            text: text.bytes,
        };
        cells = cells.saturating_add(load.cells);
        largest = largest.max(text.largest);
        reject_if_cell_exceeds_batch(path, name, cells, text.largest)?;
        held.push(charge_ods(
            budget,
            name,
            cells,
            load.size(),
            SheetMeasure::Declares,
            memory_budget,
        )?);
        let growth = OdsLoad {
            text: (largest.saturating_mul(GROWTH_COPIES)).div_ceil(3),
            ..OdsLoad::default()
        };
        drop(charge_ods(
            budget,
            name,
            cells,
            growth.size(),
            SheetMeasure::Declares,
            memory_budget,
        )?);
    }
    Ok(())
}

const STRING_ATTRIBUTES: [&str; 3] = [
    "office:string-value",
    "office:date-value",
    "office:time-value",
];

struct OpenedCell {
    text: u64,
    formulas: u64,
    valued: bool,
    string_typed: bool,
    float_typed: bool,
    repeat: u64,
}

impl OpenedCell {
    fn read(tag: &Attributes) -> Result<Self, OdsScanError> {
        let (mut text, mut valued) = (0_u64, false);
        for name in STRING_ATTRIBUTES {
            let length = tag.value(name)?.map_or(0, |value| value.len() as u64);
            text = text.saturating_add(length);
            valued |= length > 0;
        }
        let formula = tag
            .value("table:formula")?
            .map_or(0, |value| value.len() as u64);
        let value_type = tag.value("office:value-type")?;
        Ok(Self {
            text: text.saturating_add(formula),
            formulas: u64::from(formula > 0),
            valued,
            string_typed: value_type.as_deref() == Some("string"),
            float_typed: value_type.as_deref() == Some("float"),
            repeat: tag.repeat_count("table:number-columns-repeated")?,
        })
    }

    fn close(&self, bytes: u64, padded: bool) -> OdsSheetText {
        let paragraph = self.string_typed && bytes > self.text;
        let zeros = padded && self.float_typed && bytes > self.text + 1;
        OdsSheetText {
            bytes,
            largest: bytes,
            strings: u64::from(self.valued || paragraph) + u64::from(zeros) * PADDED_CELL_STRINGS,
            formulas: self.formulas,
        }
    }
}

const REFERENCE_BYTES: u64 = 4;
const GROWTH_COPIES: u64 = 2;
const PADDED_CELL_STRINGS: u64 = 3;

fn may_be_padded(text: &[u8]) -> bool {
    let digits = text.strip_prefix(b"-").unwrap_or(text);
    digits.starts_with(b"0") && digits.iter().all(u8::is_ascii_digit)
}

fn space_run(tag: &Attributes) -> Result<u64, OdsScanError> {
    Ok(tag
        .value("text:c")?
        .map_or(1, |count| count.parse::<u64>().unwrap_or(0)))
}

#[derive(Default)]
pub(super) struct OdsTextScan {
    pub(super) sheets: Vec<OdsSheetText>,
    sheet: OdsSheetText,
    row: OdsSheetText,
    row_repeat: u64,
    opened: Option<OpenedCell>,
    bytes: u64,
    padded: bool,
    annotated: bool,
}

impl OdsTextScan {
    fn count(&mut self, bytes: u64) {
        self.bytes = self.bytes.saturating_add(bytes);
    }

    pub(super) fn event(
        &mut self,
        event: &Event,
        attributes: &Attributes,
    ) -> Result<(), OdsScanError> {
        let counted = self.opened.is_some() && !self.annotated;
        match event {
            Event::Start(tag) if tag.name().as_ref() == "office:annotation" => {
                self.annotated = true;
            }
            Event::Start(tag) | Event::Empty(tag) if counted && tag.name().as_ref() == "text:s" => {
                self.count(space_run(attributes)?);
            }
            Event::Start(tag) | Event::Empty(tag)
                if counted && matches!(tag.name().as_ref(), "text:tab" | "text:line-break") =>
            {
                self.count(1);
            }
            Event::Start(tag) => match tag.local_name().as_ref() {
                "table" => self.sheet = OdsSheetText::default(),
                "table-row" => {
                    self.row = OdsSheetText::default();
                    self.row_repeat = attributes.row_repeat_count()?;
                }
                "table-cell" | "covered-table-cell" => {
                    let cell = OpenedCell::read(attributes)?;
                    (self.bytes, self.padded) = (cell.text, false);
                    self.opened = Some(cell);
                }
                _ => {}
            },
            Event::Empty(tag) => match tag.local_name().as_ref() {
                "table" => self.sheets.push(OdsSheetText::default()),
                "table-cell" | "covered-table-cell" => {
                    let cell = OpenedCell::read(attributes)?;
                    self.row.add(&cell.close(cell.text, false), cell.repeat);
                }
                _ => {}
            },
            Event::Text(text) if counted => {
                self.count(text.len() as u64);
                self.padded |= may_be_padded(text.as_bytes());
            }
            Event::CData(text) if counted => {
                self.count(text.len() as u64);
                self.padded |= may_be_padded(text.as_bytes());
            }
            Event::GeneralRef(_) if counted => {
                self.count(REFERENCE_BYTES);
                self.padded = true;
            }
            Event::End(tag) if tag.name().as_ref() == "office:annotation" => {
                self.annotated = false;
            }
            Event::End(tag) => match tag.local_name().as_ref() {
                "table-cell" | "covered-table-cell" => {
                    let cell = self
                        .opened
                        .take()
                        .ok_or(OdsScanError::ours("table cell ended without a start"))?;
                    self.row
                        .add(&cell.close(self.bytes, self.padded), cell.repeat);
                }
                "table-row" => self.sheet.add(&self.row, self.row_repeat),
                "table" => self.sheets.push(std::mem::take(&mut self.sheet)),
                _ => {}
            },
            _ => {}
        }
        Ok(())
    }
}
