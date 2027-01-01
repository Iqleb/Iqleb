use iqleb_core::rich_content::{Document, DocumentBlock, Paragraph};

pub const NESTED_LIST_CASES: &[(&str, &str, &[&str])] = &[
    (
        "tight unordered",
        "- parent\n  - child\n- next\n",
        &["parent", "child", "next"],
    ),
    (
        "loose unordered",
        "- parent\n\n  - child\n\n- next\n",
        &["parent", "child", "next"],
    ),
    (
        "tight ordered",
        "1. parent\n   1. child\n2. next\n",
        &["parent", "child", "next"],
    ),
    (
        "loose ordered",
        "1. parent\n\n   1. child\n\n2. next\n",
        &["parent", "child", "next"],
    ),
    (
        "multiple nesting levels",
        "- parent\n  1. child\n     - grandchild\n- next\n",
        &["parent", "child", "grandchild", "next"],
    ),
    (
        "parent continuation after nested list",
        "- parent\n  - child\n\n  continuation\n- next\n",
        &["parent", "child", "continuation", "next"],
    ),
];

pub const LIST_ITEM_BLOCK_CASES: &[(&str, &str, &[&str])] = &[
    (
        "code block after tight item text",
        "1. Install the package:\n   ```\n   npm install foo\n   ```\n2. Run it.\n",
        &["Install the package:", "npm install foo", "Run it."],
    ),
    (
        "block quote after tight item text",
        "- Note first\n  > quoted remark\n- Second item\n",
        &["Note first", "quoted remark", "Second item"],
    ),
    (
        "heading after tight item text",
        "- Heading item\n  ## Sub heading\n- Second item\n",
        &["Heading item", "Sub heading", "Second item"],
    ),
    (
        "table after tight item text",
        "- Prices below\n  | a | b |\n  | - | - |\n  | 1 | 2 |\n- Second item\n",
        &["Prices below", "a | b\n1 | 2", "Second item"],
    ),
    (
        "blocks that open their items",
        "- ## Heading\n- ```\n  code\n  ```\n- | a | b |\n  | - | - |\n  | 1 | 2 |\n- text\n",
        &["Heading", "code", "", "a | b\n1 | 2", "text"],
    ),
];

pub fn block_texts(document: &Document) -> Vec<String> {
    document.sections[0]
        .blocks
        .iter()
        .map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => paragraph_text(paragraph),
            DocumentBlock::Table(table) => table
                .rows
                .iter()
                .map(|row| {
                    row.cells
                        .iter()
                        .map(|cell| cell.paragraphs.iter().map(paragraph_text).collect())
                        .collect::<Vec<String>>()
                        .join(" | ")
                })
                .collect::<Vec<_>>()
                .join("\n"),
            other => panic!("expected a paragraph or table, found {other:?}"),
        })
        .collect()
}

fn paragraph_text(paragraph: &Paragraph) -> String {
    paragraph
        .runs
        .iter()
        .map(|run| run.text.as_str())
        .collect::<String>()
        .trim_end_matches('\n')
        .to_owned()
}
