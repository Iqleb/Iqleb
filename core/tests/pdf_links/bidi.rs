use super::support::{document, links, paragraphs, uri_annotation, EXAMPLE};

fn fontless_pdf(line: &str, annotation: &str) -> Vec<u8> {
    let content = format!("BT /F1 10 Tf 72 700 Td ({line}) Tj ET");
    format!(
        "%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Annots [5 0 R] >>\nendobj\n4 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n5 0 obj\n{annotation}\nendobj\ntrailer << /Root 1 0 R >>\n%%EOF\n",
        content.len()
    )
    .into_bytes()
}

#[test]
fn a_link_on_a_line_the_bidirectional_reordering_rewrites_is_dropped() {
    let visual = "abc \u{5d0}\u{5d1}\u{5d2} def";
    let bytes = fontless_pdf(
        visual,
        &uri_annotation([92.0, 698.0, 107.0, 712.0], EXAMPLE),
    );

    let document = document(&bytes);

    let text: String = paragraphs(&document)[0]
        .runs
        .iter()
        .map(|run| run.text.as_str())
        .collect();
    assert_ne!(text, visual);
    assert_eq!(links(&document), []);
}
