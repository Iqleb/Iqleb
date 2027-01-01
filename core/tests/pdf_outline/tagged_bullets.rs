use std::path::PathBuf;

use super::support::{built_outline, markdown, outline, tagged_pdf};

fn list_pdf(marker_size: u32, marker_x: u32, text_x: u32) -> Vec<u8> {
    let objects = [
        "<< /Type /StructTreeRoot /K [7 0 R] >>",
        "<< /S /L /P 6 0 R /Pg 3 0 R /K [8 0 R 11 0 R] >>",
        "<< /S /LI /P 7 0 R /Pg 3 0 R /K [9 0 R 10 0 R] >>",
        "<< /S /Lbl /P 8 0 R /Pg 3 0 R /K 0 >>",
        "<< /S /LBody /P 8 0 R /Pg 3 0 R /K 1 >>",
        "<< /S /LI /P 7 0 R /Pg 3 0 R /K [12 0 R 13 0 R] >>",
        "<< /S /Lbl /P 11 0 R /Pg 3 0 R /K 2 >>",
        "<< /S /LBody /P 11 0 R /Pg 3 0 R /K 3 >>",
    ];
    let mut content = String::new();
    for (index, (y, label, text)) in [(680, "-", "first item"), (660, "-", "second item")]
        .into_iter()
        .enumerate()
    {
        content.push_str(&format!(
            "/Lbl <</MCID {}>> BDC BT /F1 {marker_size} Tf {marker_x} {y} Td ({label}) Tj ET EMC\n/LBody <</MCID {}>> BDC BT /F1 12 Tf {text_x} {y} Td ({text}) Tj ET EMC\n",
            index * 2,
            index * 2 + 1
        ));
    }
    tagged_pdf(&content, &objects)
}

#[test]
fn a_smaller_marker_drawn_apart_from_its_item_text_joins_the_item() {
    assert_eq!(
        built_outline(&list_pdf(9, 90, 108)).items,
        [(0, "first item".to_owned()), (0, "second item".to_owned())]
    );
}

#[test]
fn the_libreoffice_bullet_list_fixture_keeps_each_bullet_with_its_text() {
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("pdf")
        .join("libreoffice-tagged.pdf");

    assert_eq!(
        outline(&source).items,
        [
            (0, "First finding item".to_owned()),
            (0, "Second finding item".to_owned()),
            (0, "Third finding item".to_owned())
        ]
    );
    let markdown = markdown(&source);
    assert!(
        markdown.contains("- First finding item\n\n- Second finding item\n\n- Third finding item"),
        "{markdown}"
    );
}
