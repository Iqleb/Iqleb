use iqleb_core::rich_content::ObjectContent;

use super::support::{
    deck_with_slide, objects, read_parts, refusal, table_xml, with_table_styles, Parts,
};

const FRAME: (f32, f32, f32, f32) = (50.0, 50.0, 400.0, 130.0);

fn family(id: u32, rows: usize, columns: usize) -> String {
    let full = vec![""; columns];
    let mut cells: Vec<(i64, &[&str])> = vec![(370_840, &full)];
    cells.resize(rows, (370_840, &full[..1]));
    table_xml(id, FRAME, ">", &vec![914_400; columns], &cells)
}

#[test]
fn the_model_of_a_whole_deck_is_bounded() {
    let slide: String = (10..14).map(|id| family(id, 200, 200)).collect();
    let (kind, message) = refusal(&deck_with_slide("", &slide), "deck.pptx");
    assert_eq!(kind, "limit-exceeded");
    assert!(message.contains("table cells"), "{message}");
}

#[test]
fn a_deck_within_the_bound_still_reads() {
    let deck = read_parts(&deck_with_slide("", &family(10, 40, 30)));
    let ObjectContent::Table(table) = &objects(&deck, 0)[0].content else {
        panic!("expected a table");
    };
    assert_eq!(table.rows.len(), 40);
    assert!(table.rows.iter().all(|row| row.cells.len() == 30));
    assert!(table.rows[1].cells[1].paragraphs.is_empty());
}

fn styled(children: usize) -> Parts {
    let table = table_xml(
        10,
        FRAME,
        "><a:tableStyleId>{00000000-0000-0000-0000-000000000001}</a:tableStyleId>",
        &[914_400],
        &[(370_840, &[""])],
    );
    let parts = "<a:left/>".repeat(children);
    with_table_styles(
        deck_with_slide("", &table),
        &format!(
            r#"<a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" def=""><a:tblStyle styleId="{{00000000-0000-0000-0000-000000000001}}" styleName="Style"><a:wholeTbl><a:tcStyle><a:tcBdr>{parts}</a:tcBdr></a:tcStyle></a:wholeTbl></a:tblStyle></a:tblStyleLst>"#
        ),
    )
}

#[test]
fn the_size_of_a_table_style_is_bounded() {
    read_parts(&styled(500));
    let (kind, message) = refusal(&styled(5_000), "deck.pptx");
    assert_eq!(kind, "limit-exceeded");
    assert!(message.contains("table style"), "{message}");
}
