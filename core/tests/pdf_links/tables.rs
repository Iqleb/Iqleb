use iqleb_core::rich_content::{DocumentPageContent, PageElementContent};

use super::support::{document, plain, span, uri_annotation, EXAMPLE};

fn cell(y: u32, x: u32, text: &str) -> String {
    format!("BT /F1 10 Tf {x} {y} Td ({text}) Tj ET\n")
}

fn grid() -> String {
    [
        cell(700, 72, "Name"),
        cell(700, 300, "Site"),
        cell(686, 72, "Visit the site"),
        cell(686, 300, "other"),
    ]
    .concat()
}

fn cell_links(bytes: &[u8]) -> Vec<(String, String)> {
    let document = document(bytes);
    let mut found = Vec::new();
    for page in &document.pages {
        let DocumentPageContent::Semantic(elements) = &page.content else {
            continue;
        };
        for element in elements {
            let PageElementContent::Table(table) = &element.content else {
                continue;
            };
            for paragraph in table
                .rows
                .iter()
                .flat_map(|row| &row.cells)
                .flat_map(|cell| &cell.paragraphs)
            {
                for run in &paragraph.runs {
                    if let Some(link) = &run.link {
                        found.push((run.text.clone(), link.target.clone()));
                    }
                }
            }
        }
    }
    found
}

#[test]
fn a_link_inside_a_table_cell_keeps_its_run() {
    let bytes = plain(&grid(), &[uri_annotation(span(686, 10, 14), EXAMPLE)]);

    assert_eq!(
        cell_links(&bytes),
        [("site".to_owned(), EXAMPLE.to_owned())]
    );
}

#[test]
fn a_table_without_links_has_none() {
    assert_eq!(cell_links(&plain(&grid(), &[])), []);
}
