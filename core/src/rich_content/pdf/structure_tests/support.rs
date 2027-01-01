use super::*;

pub(super) const FONT_BODY: &str = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>";

pub(super) fn content_body(text: &str) -> String {
    let content = format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET");
    stream_object(&content)
}

pub(super) fn tree_objects(root: u32, text: &str) -> Vec<(u32, String)> {
    vec![
        (root, format!("<< /Type /Catalog /Pages {} 0 R >>", root + 1)),
        (
            root + 1,
            format!("<< /Type /Pages /Kids [{} 0 R] /Count 1 >>", root + 2),
        ),
        (
            root + 2,
            format!(
                "<< /Type /Page /Parent {} 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents {} 0 R >>",
                root + 1,
                root + 3
            ),
        ),
        (root + 3, content_body(text)),
    ]
}

pub(super) fn first_revision(text: &str) -> (Vec<u8>, usize) {
    let mut data = b"%PDF-1.4\n".to_vec();
    let mut objects = tree_objects(1, text);
    objects.push((5, FONT_BODY.to_owned()));
    let xref = classic_section(&mut data, &objects, "/Root 1 0 R");
    (data, xref)
}

pub(super) fn write_objects(data: &mut Vec<u8>, objects: &[(u32, String)]) -> Vec<(u32, usize)> {
    objects
        .iter()
        .map(|(number, body)| {
            let offset = data.len();
            data.extend_from_slice(format!("{number} 0 obj\n{body}\nendobj\n").as_bytes());
            (*number, offset)
        })
        .collect()
}

pub(super) fn classic_section(
    data: &mut Vec<u8>,
    objects: &[(u32, String)],
    trailer: &str,
) -> usize {
    let offsets = write_objects(data, objects);
    let xref = data.len();
    let trailer = trailer.replace("SELF", &xref.to_string());
    data.extend_from_slice(b"xref\n");
    for (number, offset) in offsets {
        data.extend_from_slice(format!("{number} 1\n{offset:010} 00000 n \n").as_bytes());
    }
    data.extend_from_slice(
        format!("trailer\n<< /Size 200 {trailer} >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    xref
}

pub(super) fn assert_text(data: &[u8], present: &str, absent: &str) {
    let text = document_text(data, &ProcessingLimits::default()).expect("PDF converts");
    assert!(text.contains(present), "missing {present}");
    assert!(!text.contains(absent), "stale {absent}");
}
