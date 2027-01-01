use super::support::{document, links, rect_text, EXAMPLE};

fn scan(content: &str, annotation: &str) -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> /XObject << /Im0 6 0 R >> >> /Contents 4 0 R /Annots [7 0 R] >>".to_owned(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>".to_owned(),
        "<< /Type /XObject /Subtype /Image /Width 60 /Height 20 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length 4 >>\nstream\nabcd\nendstream".to_owned(),
        annotation.to_owned(),
    ];
    let mut data = "%PDF-1.4\n".to_owned();
    for (index, object) in objects.iter().enumerate() {
        data.push_str(&format!("{} 0 obj\n{object}\nendobj\n", index + 1));
    }
    data.push_str("trailer << /Root 1 0 R >>\n%%EOF\n");
    data.into_bytes()
}

fn link_over_first_word() -> String {
    format!(
        "<< /Type /Annot /Subtype /Link /Rect {} /A << /S /URI /URI ({EXAMPLE}) >> >>",
        rect_text([72.0, 698.0, 114.0, 710.0])
    )
}

#[test]
fn the_recognised_text_kept_over_an_omitted_scan_is_linked() {
    let content =
        "q 400 0 0 100 50 600 cm /Im0 Do Q BT /F1 10 Tf 3 Tr 72 700 Td (Scanned words here) Tj ET";

    let document = document(&scan(content, &link_over_first_word()));

    assert_eq!(
        links(&document),
        [("Scanned".to_owned(), EXAMPLE.to_owned())]
    );
}
