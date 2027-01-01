use super::tests::desktop_json;
use super::*;

pub(super) const ONE_PIXEL_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x38, 0xC1, 0xC5, 0x05,
    0x00, 0x02, 0x7A, 0x00, 0xDD, 0x67, 0x27, 0x42, 0x7D, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E,
    0x44, 0xAE, 0x42, 0x60, 0x82,
];

#[test]
fn a_preview_that_shows_the_whole_document_carries_no_truncation_flag() {
    let (value, _) = desktop_json("notes.md", "# Title\n\nBody.\n");
    assert!(value.get("previewTruncated").is_none());
    assert_eq!(value["previewBlocks"].as_array().unwrap().len(), 2);
}

#[test]
fn a_preview_cut_at_its_block_bound_says_so_at_the_top_level() {
    let long: String = (0..200)
        .map(|line| format!("Paragraph {line}.\n\n"))
        .collect();
    let (value, _) = desktop_json("long.md", &long);
    assert_eq!(value["previewTruncated"], true);
    assert!(value["previewBlocks"].as_array().unwrap().len() < 200);
    assert!(value["document"].get("previewTruncated").is_none());
}

#[test]
fn a_thumbnail_takes_the_frame_it_is_asked_for_and_refuses_one_the_file_lacks() {
    let dir = tempfile::tempdir().expect("temp dir");
    let png = dir.path().join("one.png");
    std::fs::write(&png, ONE_PIXEL_PNG).expect("write input");
    let thumbnail =
        |frame| tauri::async_runtime::block_on(image_thumbnail(png.display().to_string(), frame));
    assert!(thumbnail(None).is_ok());
    assert!(thumbnail(Some(0)).is_ok());
    assert!(thumbnail(Some(1)).is_err());
}

fn paged_pdf(pages: usize) -> String {
    let kids: String = (0..pages)
        .map(|page| format!("{} 0 R ", 3 + 2 * page))
        .collect();
    let content = "BT /F1 10 Tf 1 0 0 1 72 700 Tm (A sentence.) Tj ET";
    let mut pdf = format!(
        "%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
         2 0 obj\n<< /Type /Pages /Kids [{kids}] /Count {pages} >>\nendobj\n"
    );
    for page in 0..pages {
        pdf.push_str(&format!(
            "{} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {} 0 R >>\nendobj\n\
             {} 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n",
            3 + 2 * page,
            4 + 2 * page,
            4 + 2 * page,
            content.len()
        ));
    }
    pdf.push_str("trailer << /Root 1 0 R >>\n%%EOF\n");
    pdf
}

#[test]
fn a_pdf_preview_cut_at_its_block_bound_says_so_at_the_top_level() {
    assert!(desktop_json("short.pdf", &paged_pdf(1))
        .0
        .get("previewTruncated")
        .is_none());
    let (value, _) = desktop_json("long.pdf", &paged_pdf(81));
    assert_eq!(value["previewTruncated"], true);
    assert_eq!(value["previewBlocks"].as_array().unwrap().len(), 80);
}
