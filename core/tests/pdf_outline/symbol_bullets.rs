use super::support::{convert_text, fixture, markdown, outline};
use iqleb_core::OutputFormat;

const FIXTURES: [&str; 2] = ["word-bullets.pdf", "word-bullets-tagged.pdf"];

#[test]
fn symbol_and_wingdings_bullets_become_list_items() {
    let expected: Vec<(u8, String)> = (0..5)
        .flat_map(|list| [(0, format!("alpha {list}")), (0, format!("beta {list}"))])
        .collect();
    for name in FIXTURES {
        assert_eq!(outline(&fixture(name)).items, expected, "{name}");
    }
}

#[test]
fn symbol_and_wingdings_bullets_are_written_as_markdown_bullets() {
    for name in FIXTURES {
        let markdown = markdown(&fixture(name));
        for list in 0..5 {
            assert!(
                markdown.contains(&format!("- alpha {list}\n\n- beta {list}\n")),
                "{name}: {markdown}"
            );
        }
        assert!(
            !markdown
                .chars()
                .any(|character| ('\u{F000}'..='\u{F0FF}').contains(&character)),
            "{name}: {markdown}"
        );
    }
}

#[test]
fn symbol_and_wingdings_bullets_are_written_as_a_bullet_in_plain_text() {
    for name in FIXTURES {
        let text = convert_text(&fixture(name), OutputFormat::PlainText);
        for list in 0..5 {
            assert!(
                text.contains(&format!("\u{2022} alpha {list}")),
                "{name}: {text}"
            );
        }
    }
}
