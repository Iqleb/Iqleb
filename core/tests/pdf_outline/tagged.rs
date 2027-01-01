use iqleb_core::rich_content::HeadingLevel;

use super::support::{
    built_markdown, built_outline, fixture, markdown, outline, pdf_bytes, tagged_pdf,
};

#[test]
fn tagged_structure_gives_headings_and_nested_lists_at_body_size() {
    let markdown = markdown(&fixture("tagged.pdf"));

    assert_eq!(
        markdown,
        "# Overview\n\nPlain paragraph text.\n\n## Details\n\n1. first\n\n2. second\n\n   - nested\n\nClosing words.\n"
    );
}

#[test]
fn tagged_levels_and_nesting_reach_the_model() {
    let outline = outline(&fixture("tagged.pdf"));

    assert_eq!(
        outline.headings,
        [
            (HeadingLevel::Level1, "Overview".to_owned()),
            (HeadingLevel::Level2, "Details".to_owned())
        ]
    );
    assert_eq!(
        outline.items,
        [
            (0, "first".to_owned()),
            (0, "second".to_owned()),
            (1, "nested".to_owned())
        ]
    );
}

#[test]
fn a_cyclic_structure_tree_is_ignored_and_the_size_heuristic_applies() {
    let markdown = markdown(&fixture("tagged-cyclic.pdf"));

    assert!(markdown.starts_with("# Fallback Title\n"), "{markdown}");
}

#[test]
fn an_oversized_structure_tree_is_ignored_not_refused() {
    let (first, half) = (10, 10_050);
    let section = |from: usize| {
        let kids: String = (from..from + half).map(|n| format!("{n} 0 R ")).collect();
        format!("<< /S /Sect /K [{kids}] >>")
    };
    let mut objects =
        vec!["<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>".to_owned()];
    objects.push("<< /Type /StructTreeRoot /K [8 0 R 9 0 R] >>".to_owned());
    objects.push(section(first));
    objects.push(section(first + half));
    objects.push("<< /S /H1 /Pg 3 0 R /K 0 >>".to_owned());
    objects.extend((1..2 * half).map(|_| "<< /S /P >>".to_owned()));
    let content = "BT /F1 24 Tf 72 700 Td (Large Title) Tj ET\n/P <</MCID 0>> BDC BT /F1 12 Tf 72 660 Td (Body text line one) Tj ET EMC\nBT /F1 12 Tf 72 640 Td (Body text line two) Tj ET\nBT /F1 12 Tf 72 620 Td (Body text line three) Tj ET";
    let markdown = built_markdown(&pdf_bytes(content, "/StructTreeRoot 7 0 R", &objects));

    assert!(markdown.starts_with("# Large Title\n"), "{markdown}");
    assert!(!markdown.contains("# Body text"), "{markdown}");
}

#[test]
fn a_marked_content_reference_dictionary_tags_its_line() {
    let objects = [
        "<< /Type /StructTreeRoot /K [7 0 R] >>",
        "<< /S /H2 /P 6 0 R /Pg 3 0 R /K [<< /Type /MCR /Pg 3 0 R /MCID 0 >>] >>",
    ];
    let content = "/H2 <</MCID 0>> BDC BT /F1 12 Tf 72 700 Td (Via reference) Tj ET EMC\nBT /F1 12 Tf 72 680 Td (Plain line) Tj ET";
    let bytes = tagged_pdf(content, &objects);

    assert!(built_markdown(&bytes).starts_with("## Via reference\n"));
}

#[test]
fn a_label_on_its_own_line_is_the_marker_of_the_item_that_follows() {
    let objects = [
        "<< /Type /StructTreeRoot /K [7 0 R] >>",
        "<< /S /L /P 6 0 R /Pg 3 0 R /K [8 0 R] >>",
        "<< /S /LI /P 7 0 R /Pg 3 0 R /K [9 0 R 10 0 R] >>",
        "<< /S /Lbl /P 8 0 R /Pg 3 0 R /K 0 >>",
        "<< /S /LBody /P 8 0 R /Pg 3 0 R /K 1 >>",
    ];
    let content = "BT /F1 12 Tf 72 700 Td /Lbl <</MCID 0>> BDC (1.) Tj EMC ET\nBT /F1 12 Tf 72 680 Td /LBody <</MCID 1>> BDC (first) Tj EMC ET";
    let bytes = tagged_pdf(content, &objects);

    assert_eq!(built_outline(&bytes).items, [(0, "first".to_owned())]);
    assert_eq!(built_markdown(&bytes), "1. first\n");
}

#[test]
fn a_nested_marked_content_span_does_not_end_the_tagged_one() {
    let objects = [
        "<< /Type /StructTreeRoot /K [7 0 R] >>",
        "<< /S /H1 /P 6 0 R /Pg 3 0 R /K 0 >>",
    ];
    let content = "/H1 <</MCID 0>> BDC /Span BMC EMC BT /F1 12 Tf 72 700 Td (After span) Tj ET EMC\nBT /F1 12 Tf 72 680 Td (Plain line) Tj ET";
    let bytes = tagged_pdf(content, &objects);

    assert!(built_markdown(&bytes).starts_with("# After span\n"));
}
