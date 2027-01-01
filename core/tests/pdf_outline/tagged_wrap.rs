use super::support::{built_markdown, heading_lines, tagged_pdf};

#[test]
fn a_tagged_heading_spanning_two_lines_is_one_heading() {
    let objects = [
        "<< /Type /StructTreeRoot /K [7 0 R] >>",
        "<< /S /H1 /P 6 0 R /Pg 3 0 R /K 0 >>",
    ];
    let content = "/H1 <</MCID 0>> BDC BT /F1 12 Tf 72 700 Td (Wrapped heading first) Tj ET BT /F1 12 Tf 72 686 Td (and its second half) Tj ET EMC\nBT /F1 12 Tf 72 640 Td (Plain line) Tj ET";
    let bytes = tagged_pdf(content, &objects);

    let markdown = built_markdown(&bytes);

    assert_eq!(
        heading_lines(&markdown),
        ["# Wrapped heading first and its second half"],
        "{markdown}"
    );
    assert!(markdown.contains("Plain line"), "{markdown}");
}
