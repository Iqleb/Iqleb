use super::support::{built_outline, tagged_pdf};

#[test]
fn a_tagged_list_item_outside_any_list_is_at_the_outer_level() {
    let objects = [
        "<< /Type /StructTreeRoot /K [7 0 R] >>",
        "<< /S /LI /P 6 0 R /Pg 3 0 R /K 0 >>",
    ];
    let content = "/LI <</MCID 0>> BDC BT /F1 12 Tf 72 700 Td (Orphan entry) Tj ET EMC\nBT /F1 12 Tf 72 640 Td (Plain line) Tj ET";
    let bytes = tagged_pdf(content, &objects);

    assert_eq!(
        built_outline(&bytes).items,
        [(0, "Orphan entry".to_owned())]
    );
}
