use super::super::read_rtf_bytes;
use super::LIST_STEPS;
use crate::rich_content::{Document, DocumentBlock};
use crate::test_support::Xorshift;

impl Xorshift {
    fn document(&mut self, items: usize) -> String {
        let definition = "{\\listlevel\\levelnfc0}".repeat(9);
        let overrides: String = (1..=items)
            .map(|id| format!("{{\\listoverride\\listid1\\ls{id}}}"))
            .collect();
        let paragraphs: String = (1..=items).map(|id| paragraph(id, self.index(9))).collect();
        format!("{{\\rtf1\\ansi{{\\*\\listtable{{\\list{definition}\\listid1}}}}{{\\*\\listoverridetable{overrides}}}{paragraphs}}}")
    }
}

fn paragraph(id: usize, level: usize) -> String {
    format!("\\pard\\ls{id}\\ilvl{level} a\\par ")
}

fn numbers(document: &Document) -> Vec<u32> {
    let blocks = document.sections.iter().flat_map(|section| &section.blocks);
    blocks
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => paragraph.list.as_ref()?.number,
            _ => None,
        })
        .collect()
}

fn steps(items: usize) -> usize {
    let text = Xorshift(0x9e37_79b9).document(items);
    LIST_STEPS.with(|steps| steps.set(0));
    let report = read_rtf_bytes(text.as_bytes()).unwrap();
    assert_eq!(numbers(&report.document).len(), items);
    LIST_STEPS.with(std::cell::Cell::get)
}

#[test]
fn seeded_lists_are_numbered_with_work_in_step_with_the_file() {
    let small = steps(300);
    assert!(small > 0);
    let large = steps(8 * 300);
    assert!(large <= 12 * small, "{small} then {large}");
}

#[test]
fn a_level_starts_again_under_the_next_item_of_its_own_list_only() {
    let items = [
        (1, 0),
        (1, 1),
        (1, 8),
        (2, 1),
        (1, 1),
        (1, 8),
        (1, 0),
        (2, 1),
        (1, 1),
    ];
    let definition = "{\\listlevel\\levelnfc0}".repeat(9);
    let paragraphs: String = items
        .iter()
        .map(|(id, level)| paragraph(*id, *level))
        .collect();
    let text = format!("{{\\rtf1\\ansi{{\\*\\listtable{{\\list{definition}\\listid1}}}}{{\\*\\listoverridetable{{\\listoverride\\listid1\\ls1}}{{\\listoverride\\listid1\\ls2}}}}{paragraphs}}}");
    let report = read_rtf_bytes(text.as_bytes()).unwrap();
    assert_eq!(numbers(&report.document), [1, 1, 1, 1, 2, 1, 2, 2, 1]);
}
