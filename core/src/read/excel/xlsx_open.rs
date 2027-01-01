use std::io::{BufRead, BufReader};
use std::path::Path;

use quick_xml::events::Event;
use quick_xml::Reader;

use super::element_depth::skip_text;
use crate::read::guard::Budget;
use crate::IqlebError;

const STYLE_BYTES: u64 = 2 * size_of::<calamine::Style>() as u64;

#[derive(Default)]
struct Copies {
    count: u64,
    longest: u64,
}

impl Copies {
    fn size(&self, fixed: u64) -> u64 {
        self.count
            .saturating_mul(self.longest.saturating_mul(2).saturating_add(fixed))
    }
}

pub(super) fn check(path: &Path, budget: &Budget) -> Result<(), IqlebError> {
    let Ok(mut archive) = crate::shared_archive::open(path) else {
        return Ok(());
    };
    let (mut styles, mut sheets) = (Copies::default(), Copies::default());
    for index in 0..archive.len() {
        if let Ok(entry) = archive.by_index(index) {
            count(BufReader::new(entry), &mut styles, &mut sheets);
        }
    }
    let size = styles.size(STYLE_BYTES).saturating_add(sheets.size(0));
    budget.keep("workbook", size)
}

fn count(part: impl BufRead, styles: &mut Copies, sheets: &mut Copies) {
    let mut reader = Reader::from_reader(part);
    reader.config_mut().check_end_names = false;
    let mut buf = Vec::new();
    loop {
        buf.clear();
        let Ok(event) = reader.read_event_into(&mut buf) else {
            return;
        };
        match event {
            Event::Start(tag) | Event::Empty(tag) => {
                let length = tag.len() as u64;
                match tag.local_name().as_ref() {
                    "xf" => styles.count += 1,
                    "name" | "numFmt" => styles.longest = styles.longest.max(length),
                    "sheet" => sheets.count += 1,
                    "Relationship" => sheets.longest = sheets.longest.max(length),
                    _ => {}
                }
            }
            Event::Text(_) => continue,
            Event::Eof => return,
            _ => {}
        }
        if skip_text(reader.get_mut()).is_err() {
            return;
        }
    }
}
