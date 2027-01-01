use iqleb_core::rich_content::HeadingLevel;

use super::support::{built_outline, pdf_bytes};

#[test]
fn tagged_headings_reach_all_six_levels() {
    let mut objects = vec![format!(
        "<< /Type /StructTreeRoot /K [{}] >>",
        (7..=12)
            .map(|id| format!("{id} 0 R"))
            .collect::<Vec<_>>()
            .join(" ")
    )];
    let mut content = String::new();
    for level in 1..=6 {
        objects.push(format!(
            "<< /S /H{level} /P 6 0 R /Pg 3 0 R /K {} >>",
            level - 1
        ));
        content.push_str(&format!(
            "/H{level} <</MCID {}>> BDC BT /F1 12 Tf 72 {} Td (Heading {level}) Tj ET EMC\n",
            level - 1,
            700 - 40 * level
        ));
    }
    let bytes = pdf_bytes(&content, "/StructTreeRoot 6 0 R", &objects);

    assert_eq!(
        built_outline(&bytes).headings,
        [
            (HeadingLevel::Level1, "Heading 1".to_owned()),
            (HeadingLevel::Level2, "Heading 2".to_owned()),
            (HeadingLevel::Level3, "Heading 3".to_owned()),
            (HeadingLevel::Level4, "Heading 4".to_owned()),
            (HeadingLevel::Level5, "Heading 5".to_owned()),
            (HeadingLevel::Level6, "Heading 6".to_owned())
        ]
    );
}
