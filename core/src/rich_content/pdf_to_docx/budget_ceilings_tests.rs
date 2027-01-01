use super::*;

#[test]
fn reflow_budget_rejects_each_bridge_ceiling_before_docx_staging() {
    let document = Document::default();

    let mut blocks = ReflowBudget::new(&document).expect("empty document budget");
    blocks.blocks = MAX_REFLOWED_BLOCKS;
    assert_eq!(
        blocks.image().expect_err("block ceiling").kind(),
        "limit-exceeded"
    );

    let mut cells = ReflowBudget::new(&document).expect("empty document budget");
    cells.cells = MAX_REFLOWED_TABLE_CELLS;
    let table = super::super::SimpleTable {
        rows: vec![super::super::TableRow {
            cells: vec![super::super::TableCell::default()],
        }],
        ..super::super::SimpleTable::default()
    };
    assert_eq!(
        cells.table(&table).expect_err("table-cell ceiling").kind(),
        "limit-exceeded"
    );

    let mut text = ReflowBudget::new(&document).expect("empty document budget");
    assert_eq!(
        text.text(&"x".repeat(MAX_REFLOWED_TEXT_BYTES + 1))
            .expect_err("text ceiling")
            .kind(),
        "limit-exceeded"
    );

    let mut xml = ReflowBudget::new(&document).expect("empty document budget");
    xml.estimated_xml_bytes = MAX_REFLOWED_DOCUMENT_XML_BYTES;
    assert_eq!(
        xml.image().expect_err("estimated XML ceiling").kind(),
        "limit-exceeded"
    );

    let mut events = ReflowBudget::new(&document).expect("empty document budget");
    events.xml_events = events.max_xml_events;
    let error = events.image().expect_err("XML event ceiling");
    assert_eq!(error.kind(), "limit-exceeded");
    assert!(error.to_string().contains("reflowed document XML events"));
}
