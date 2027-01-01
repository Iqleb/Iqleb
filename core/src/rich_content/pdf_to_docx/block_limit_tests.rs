use super::*;

fn page_pdf(contents: &[Option<&str>]) -> Vec<u8> {
    let kids = (0..contents.len())
        .map(|index| format!("{} 0 R", 4 + index))
        .collect::<Vec<_>>()
        .join(" ");
    let mut data = b"%PDF-1.4\n".to_vec();
    data.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
    data.extend_from_slice(
        format!(
            "2 0 obj\n<< /Type /Pages /Kids [{kids}] /Count {} >>\nendobj\n",
            contents.len()
        )
        .as_bytes(),
    );
    data.extend_from_slice(
        b"3 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n",
    );
    for (index, content) in contents.iter().enumerate() {
        let reference = match content {
            Some(_) => " /Contents 99 0 R",
            None => " /Contents 98 0 R",
        };
        data.extend_from_slice(
            format!(
                "{} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >>{reference} >>\nendobj\n",
                4 + index
            )
            .as_bytes(),
        );
    }
    let content = contents.iter().flatten().next().copied().unwrap_or("");
    data.extend_from_slice(
        format!(
            "99 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n",
            content.len()
        )
        .as_bytes(),
    );
    data.extend_from_slice(b"xref\n0 1\n0000000000 65535 f \ntrailer\n<< /Size 100 /Root 1 0 R >>\nstartxref\n0\n%%EOF\n");
    data
}

const THREE_LINES: &str = "BT /F1 12 Tf 72 700 Td (A) Tj ET\nBT /F1 12 Tf 72 680 Td (B) Tj ET\nBT /F1 12 Tf 72 660 Td (C) Tj ET";

fn convert_with_block_limit(
    data: &[u8],
    max_blocks: usize,
) -> Result<PdfToDocxReport, PdfToDocxError> {
    let directory = tempfile::tempdir().expect("temp dir");
    let input = directory.path().join("in.pdf");
    std::fs::write(&input, data).expect("write pdf");
    pdf_to_docx_within(
        &input,
        &directory.path().join("out.docx"),
        OnExisting::Replace,
        false,
        false,
        false,
        &ConversionCancellation::new(),
        |_| {},
        max_blocks,
    )
}

#[test]
fn the_block_limit_refuses_as_soon_as_a_page_crosses_it() {
    let data = page_pdf(&[Some(THREE_LINES), None]);
    let error = convert_with_block_limit(&data, 2).expect_err("limit refuses");
    assert_eq!(error.kind(), "limit-exceeded");
    assert_eq!(error.stage(), "reflow");
    assert!(error
        .to_string()
        .contains("reflowed document blocks reached 3, above the PDF-to-DOCX limit of 2"));
}

#[test]
fn a_document_exactly_at_the_block_limit_converts() {
    let data = page_pdf(&[Some(THREE_LINES)]);
    assert_eq!(
        convert_with_block_limit(&data, 3).expect("at limit").pages,
        1
    );
    let error = convert_with_block_limit(&data, 2).expect_err("over limit");
    assert_eq!(error.kind(), "limit-exceeded");
}
