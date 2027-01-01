use std::mem::size_of;
use std::path::Path;

use super::{read_bytes_within, read_file_within, RtfFileReadError};
use crate::read::guard::Budget;
use crate::rich_content::{Document, DocumentBlock, Paragraph};

const PARAGRAPHS: usize = 400;
const ROOMY: u64 = 1 << 30;

struct RtfFamily(u64);

impl RtfFamily {
    fn next(&mut self, bound: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 8) % bound
    }

    fn word(&mut self) -> String {
        (0..1 + self.next(9))
            .map(|_| char::from(b'a' + self.next(26) as u8))
            .collect()
    }

    fn piece(&mut self) -> String {
        let word = self.word();
        match self.next(5) {
            0 => format!("{{\\b {word}}}"),
            1 => format!("{{\\i {word}}}"),
            2 => format!("{{\\fs{} {word}}}", 16 + self.next(20)),
            3 => {
                let host = self.word();
                format!("{{\\field{{\\*\\fldinst HYPERLINK \"https://{host}.example\"}}{{\\fldrslt {word}}}}}")
            }
            _ => word,
        }
    }

    fn document(seed: u64, paragraphs: usize) -> Vec<u8> {
        let mut family = Self(seed);
        let mut rtf = String::from("{\\rtf1\\ansi ");
        for _ in 0..paragraphs {
            if family.next(6) == 0 {
                let (author, first, second) = (family.word(), family.word(), family.word());
                rtf.push_str(&format!(
                    "{{\\info{{\\author {author}}}{{\\keywords {first}, {second}}}}}"
                ));
            }
            let table = family.next(4) == 0;
            rtf.push_str(if table { "\\pard\\intbl " } else { "\\pard " });
            for _ in 0..1 + family.next(8) {
                rtf.push_str(&family.piece());
            }
            rtf.push_str(match (table, family.next(3)) {
                (true, 0) => "\\cell\\row ",
                (true, 1) => "\\cell ",
                _ => "\\par ",
            });
        }
        rtf.push('}');
        rtf.into_bytes()
    }
}

fn list_bytes<T>(list: &Vec<T>) -> usize {
    list.capacity() * size_of::<T>()
}

fn paragraph_bytes(paragraph: &Paragraph) -> usize {
    let texts = paragraph.runs.iter().map(|run| {
        run.text.capacity() + run.link.as_ref().map_or(0, |link| link.target.capacity())
    });
    list_bytes(&paragraph.runs) + texts.sum::<usize>()
}

fn block_bytes(block: &DocumentBlock) -> usize {
    match block {
        DocumentBlock::Paragraph(paragraph) => paragraph_bytes(paragraph),
        DocumentBlock::Table(table) => {
            let cells = table.rows.iter().flat_map(|row| &row.cells).map(|cell| {
                let paragraphs = cell.paragraphs.iter().map(paragraph_bytes);
                list_bytes(&cell.paragraphs) + paragraphs.sum::<usize>()
            });
            let rows = table.rows.iter().map(|row| list_bytes(&row.cells));
            list_bytes(&table.rows) + rows.sum::<usize>() + cells.sum::<usize>()
        }
        _ => 0,
    }
}

fn paddings(document: &Document) -> usize {
    let rows = document.sections[0]
        .blocks
        .iter()
        .flat_map(|block| match block {
            DocumentBlock::Table(table) => &table.rows[..],
            _ => &[],
        });
    rows.flat_map(|row| &row.cells)
        .filter(|cell| cell.paragraphs == [Paragraph::default()])
        .count()
}

fn held_bytes(document: &Document) -> u64 {
    let info = [&document.metadata.authors, &document.metadata.keywords]
        .map(|list| list_bytes(list) + list.iter().map(String::capacity).sum::<usize>());
    let blocks = &document.sections[0].blocks;
    let held = list_bytes(blocks) + blocks.iter().map(block_bytes).sum::<usize>();
    (held + info.iter().sum::<usize>()) as u64
}

fn charged_bytes(paragraphs: usize) -> u64 {
    let budget = Budget::new(Path::new("family.rtf"), ROOMY);
    let report = read_bytes_within(&RtfFamily::document(7, paragraphs), &budget).unwrap();
    assert!(budget.used() >= held_bytes(&report.document));
    assert!(paddings(&report.document) > 0);
    budget.used()
}

#[test]
fn seeded_rtf_family_charge_covers_the_document_and_grows_with_it() {
    let (once, eightfold) = (charged_bytes(PARAGRAPHS), charged_bytes(PARAGRAPHS * 8));
    assert!(eightfold > once * 7 && eightfold < once * 9);
}

#[test]
fn a_document_past_the_memory_budget_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("family.rtf");
    std::fs::write(&path, RtfFamily::document(11, PARAGRAPHS)).unwrap();
    let budget = Budget::new(&path, 64 * 1024);
    let error = match read_file_within(&path, &budget) {
        Err(RtfFileReadError::Memory(error)) => error,
        other => panic!("{:?}", other.map(|_| ())),
    };
    assert_eq!(error.kind(), "needs-memory");
    assert!(error.to_string().contains("RTF document"), "{error}");
    let bytes = std::fs::read(&path).unwrap();
    let error = read_bytes_within(&bytes, &budget).map(|_| ()).unwrap_err();
    assert_eq!(error.kind(), "needs-memory");
}

#[test]
fn a_document_reads_the_same_when_the_memory_budget_just_holds_it() {
    let bytes = RtfFamily::document(13, PARAGRAPHS);
    let roomy = Budget::new(Path::new("family.rtf"), ROOMY);
    let expected = read_bytes_within(&bytes, &roomy).unwrap();
    let exact = Budget::new(Path::new("family.rtf"), roomy.used());
    assert_eq!(read_bytes_within(&bytes, &exact).unwrap(), expected);
}
