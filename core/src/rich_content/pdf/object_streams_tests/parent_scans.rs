use super::support::*;
use super::*;

fn staggered_pages() -> Vec<u8> {
    let mut data = b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 100 0 R >>\nendobj\n".to_vec();
    for node in 100..111u32 {
        let parent = if node == 100 {
            String::new()
        } else {
            format!("/Parent {} 0 R", node - 1)
        };
        let kids = match node {
            101 => "200 0 R 102 0 R".to_owned(),
            110 => (201..251)
                .map(|page| format!("{page} 0 R"))
                .collect::<Vec<_>>()
                .join(" "),
            _ => format!("{} 0 R", node + 1),
        };
        data.extend_from_slice(
            format!("{node} 0 obj\n<< /Type /Pages {parent} /Kids [{kids}] /Count 51 >>\nendobj\n")
                .as_bytes(),
        );
    }
    for page in 200..251u32 {
        let parent = if page == 200 { 101 } else { 110 };
        data.extend_from_slice(
            format!("{page} 0 obj\n<< /Type /Page /Parent {parent} 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>\nendobj\n").as_bytes(),
        );
    }
    data.extend_from_slice(&content_stream_object(4, "Hello"));
    data.extend_from_slice(b"5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\nxref\n0 1\n0000000000 65535 f \ntrailer\n<< /Size 300 /Root 1 0 R >>\nstartxref\n0\n%%EOF\n");
    data
}

#[test]
fn ancestors_first_reached_through_a_validated_node_are_validated_once() {
    let data = staggered_pages();
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_reference_traversals = 200;
    document_text(&data, &limits).expect("one walk per Pages node");
    limits.pdf.max_reference_traversals = 100;
    assert_eq!(
        document_text(&data, &limits).unwrap_err().code(),
        SafetyCode::LimitExceeded
    );
}
