use super::*;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SimpleTable {
    pub rows: Vec<TableRow>,
    pub list_level: Option<u8>,
    pub direction: TextDirection,
    pub header: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TableRow {
    pub cells: Vec<TableCell>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TableCell {
    pub paragraphs: Vec<Paragraph>,
}
