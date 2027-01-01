use iqleb_core::rich_content::read_pdf;

use super::pdf_import_support::{first_page_text, fixture, import_built, paragraph_texts};

fn revision(bytes: &mut Vec<u8>, objects: &[(u32, String)], trailer: &str) -> usize {
    let offsets: Vec<(u32, usize)> = objects
        .iter()
        .map(|(number, body)| {
            let offset = bytes.len();
            bytes.extend_from_slice(format!("{number} 0 obj\n{body}\nendobj\n").as_bytes());
            (*number, offset)
        })
        .collect();
    let xref = bytes.len();
    bytes.extend_from_slice(b"xref\n");
    for (number, offset) in offsets {
        bytes.extend_from_slice(format!("{number} 1\n{offset:010} 00000 n \n").as_bytes());
    }
    bytes.extend_from_slice(
        format!("trailer\n<< /Size 200 {trailer} >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    xref
}

fn document_objects(root: u32, texts: &[&str]) -> Vec<(u32, String)> {
    let kids: Vec<String> = (0..texts.len())
        .map(|index| format!("{} 0 R", root + 2 + 2 * index as u32))
        .collect();
    let mut objects = vec![
        (
            root,
            format!("<< /Type /Catalog /Pages {} 0 R >>", root + 1),
        ),
        (
            root + 1,
            format!(
                "<< /Type /Pages /Kids [{}] /Count {} >>",
                kids.join(" "),
                texts.len()
            ),
        ),
    ];
    for (index, text) in texts.iter().enumerate() {
        let page = root + 2 + 2 * index as u32;
        objects.push((
            page,
            format!(
                "<< /Type /Page /Parent {} 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents {} 0 R >>",
                root + 1,
                page + 1
            ),
        ));
        objects.push((page + 1, content_object(text)));
    }
    objects
}

fn content_object(text: &str) -> String {
    let content = format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET");
    format!(
        "<< /Length {} >>\nstream\n{content}\nendstream",
        content.len()
    )
}

fn original(texts: &[&str]) -> (Vec<u8>, usize) {
    let mut bytes = b"%PDF-1.4\n".to_vec();
    let mut objects = document_objects(30, texts);
    objects.push((
        5,
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ));
    let xref = revision(&mut bytes, &objects, "/Root 30 0 R");
    (bytes, xref)
}

fn built_page_texts(bytes: Vec<u8>) -> Vec<String> {
    let report = import_built(bytes).expect("PDF imports");
    (0..report.pages)
        .map(|page| paragraph_texts(&report, page).join("\n"))
        .collect()
}

#[test]
fn an_update_whose_trailer_moves_root_converts_the_newest_revision() {
    let report = read_pdf(&fixture("new-root-update.pdf")).expect("update imports");
    assert_eq!(first_page_text(&report), "New root");
}

#[test]
fn an_update_that_replaces_only_page_content_keeps_the_same_catalog() {
    let (mut bytes, xref) = original(&["Draft"]);
    revision(
        &mut bytes,
        &[(33, content_object("Final"))],
        &format!("/Root 30 0 R /Prev {xref}"),
    );
    assert_eq!(built_page_texts(bytes), ["Final"]);
}

#[test]
fn updates_that_remove_append_or_reorder_pages_follow_the_newest_revision() {
    let (original_bytes, xref) = original(&["One", "Two"]);
    let prev = format!("/Prev {xref}");

    let mut removed = original_bytes.clone();
    revision(
        &mut removed,
        &document_objects(10, &["Two"]),
        &format!("/Root 10 0 R {prev}"),
    );
    assert_eq!(built_page_texts(removed), ["Two"]);

    let mut appended = original_bytes.clone();
    revision(
        &mut appended,
        &document_objects(10, &["One", "Two", "Three"]),
        &format!("/Root 10 0 R {prev}"),
    );
    assert_eq!(built_page_texts(appended), ["One", "Two", "Three"]);

    let mut reordered = original_bytes;
    revision(
        &mut reordered,
        &document_objects(10, &["Two", "One"]),
        &format!("/Root 10 0 R {prev}"),
    );
    assert_eq!(built_page_texts(reordered), ["Two", "One"]);
}

#[test]
fn a_catalog_pages_node_and_page_without_a_type_convert() {
    for strip in [
        &[("<< /Type /Catalog", "<<")][..],
        &[("<< /Type /Pages", "<<")],
        &[("<< /Type /Page ", "<< ")],
        &[
            ("<< /Type /Catalog", "<<"),
            ("<< /Type /Pages", "<<"),
            ("<< /Type /Page ", "<< "),
        ],
    ] {
        let (bytes, _) = original(&["One", "Two"]);
        let mut text = String::from_utf8(bytes).unwrap();
        for (typed, bare) in strip {
            text = text.replace(typed, &format!("{bare:<width$}", width = typed.len()));
        }
        assert_eq!(built_page_texts(text.into_bytes()), ["One", "Two"]);
    }
}

#[test]
fn a_node_with_neither_a_type_nor_page_keys_still_refuses() {
    let (bytes, _) = original(&["One"]);
    let text = String::from_utf8(bytes).unwrap().replace(
        "<< /Type /Page /Parent 31 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 33 0 R >>",
        "<< /Parent 31 0 R >>",
    );
    assert_eq!(
        import_built(text.into_bytes()).err().as_deref(),
        Some("malformed")
    );
}

#[test]
fn damaged_trailers_still_convert_through_the_catalog_scan() {
    let (bytes, xref) = original(&["One"]);
    let text = String::from_utf8(bytes).unwrap();
    let startxref = format!("startxref\n{xref}\n");
    let mut variants = vec![
        text.replace(&startxref, ""),
        text.replace(&startxref, "startxref\n7\n"),
        text.replace(" /Root 30 0 R", ""),
        text.replace(" /Root 30 0 R", " /Root 99 0 R"),
        text.replace(" /Root 30 0 R", " /Root 31 0 R"),
    ];
    variants.push(text[..text.find("trailer").unwrap()].to_owned() + "%%EOF\n");
    for variant in variants {
        assert_eq!(built_page_texts(variant.into_bytes()), ["One"]);
    }
}
