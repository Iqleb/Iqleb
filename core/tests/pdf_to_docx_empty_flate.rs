use std::fs;

use iqleb_core::rich_content::{pdf_to_docx, read_docx, DocumentBlock};
use iqleb_core::ConversionCancellation;
use tempfile::TempDir;

use super::pdf_to_docx_support::{output, text};

const TEXT_PAGE: &[u8] = b"BT /F1 12 Tf 72 720 Td (Text) Tj ET";

fn pdf_with_pages(pages: &[(&str, &[u8])]) -> Vec<u8> {
    let kids: Vec<String> = (0..pages.len())
        .map(|i| format!("{} 0 R", 3 + 2 * i))
        .collect();
    let mut bytes = format!(
        "%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
2 0 obj\n<< /Type /Pages /Kids [{}] /Count {} >>\nendobj\n",
        kids.join(" "),
        pages.len()
    )
    .into_bytes();
    for (i, (dictionary, data)) in pages.iter().enumerate() {
        let page = 3 + 2 * i;
        bytes.extend_from_slice(
            format!(
                "{page} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {} 0 R >>\nendobj\n\
{} 0 obj\n<< /Length {} {dictionary} >>\nstream\n",
                page + 1,
                page + 1,
                data.len()
            )
            .as_bytes(),
        );
        bytes.extend_from_slice(data);
        bytes.extend_from_slice(b"\nendstream\nendobj\n");
    }
    bytes.extend_from_slice(b"trailer << /Root 1 0 R >>\n%%EOF\n");
    bytes
}

fn convert(directory: &TempDir, name: &str, pdf: &[u8]) -> Result<(Vec<u8>, u32), String> {
    let source = output(directory, &format!("{name}.pdf"));
    let destination = output(directory, &format!("{name}.docx"));
    fs::write(&source, pdf).unwrap();
    pdf_to_docx(&source, &destination, &ConversionCancellation::new())
        .map(|report| (fs::read(&destination).unwrap(), report.pages as u32))
        .map_err(|error| error.to_string())
}

const EMPTY_FLATE_DICTIONARIES: [&str; 5] = [
    "/Filter /FlateDecode",
    "/Filter [/FlateDecode]",
    "/Filter /FlateDecode /DecodeParms << /Predictor 12 /Columns 4 >>",
    "/Filter [/FlateDecode] /DecodeParms [<< /Predictor 2 /Columns 4 >>]",
    "/Filter [/FlateDecode] /DecodeParms [null]",
];

#[test]
fn an_empty_flate_page_converts_like_an_unfiltered_empty_page() {
    let directory = tempfile::tempdir().unwrap();
    let layouts: [Vec<&[u8]>; 3] = [
        vec![b""],
        vec![TEXT_PAGE, b"", TEXT_PAGE],
        vec![b"", TEXT_PAGE],
    ];
    for (index, layout) in layouts.iter().enumerate() {
        let plain: Vec<(&str, &[u8])> = layout.iter().map(|data| ("", *data)).collect();
        let expected = convert(
            &directory,
            &format!("plain{index}"),
            &pdf_with_pages(&plain),
        )
        .unwrap();
        assert_eq!(expected.1 as usize, layout.len());
        for (kind, dictionary) in EMPTY_FLATE_DICTIONARIES.iter().enumerate() {
            let pages: Vec<(&str, &[u8])> = layout
                .iter()
                .map(|data| {
                    if data.is_empty() {
                        (*dictionary, *data)
                    } else {
                        ("", *data)
                    }
                })
                .collect();
            let actual = convert(
                &directory,
                &format!("flate{index}-{kind}"),
                &pdf_with_pages(&pages),
            )
            .unwrap_or_else(|error| panic!("{dictionary}: {error}"));
            assert_eq!(actual, expected, "{index} {dictionary}");
        }
    }
}

#[test]
fn an_empty_flate_page_between_text_pages_keeps_page_count_and_order() {
    let directory = tempfile::tempdir().unwrap();
    let pdf = pdf_with_pages(&[
        ("", b"BT /F1 12 Tf 72 720 Td (First) Tj ET"),
        ("/Filter /FlateDecode", b""),
        ("", b"BT /F1 12 Tf 72 720 Td (Third) Tj ET"),
    ]);
    let (_, pages) = convert(&directory, "between", &pdf).unwrap();
    assert_eq!(pages, 3);
    let document = read_docx(&directory.path().join("between.docx"))
        .unwrap()
        .document;
    let blocks = &document.sections[0].blocks;
    assert_eq!(text(&blocks[0]), "First");
    assert!(
        blocks
            .iter()
            .filter(|block| matches!(block, DocumentBlock::PageBreak))
            .count()
            >= 2
    );
    assert_eq!(text(blocks.last().unwrap()), "Third");
}

#[test]
fn a_flate_stream_cut_inside_its_header_or_data_is_still_refused() {
    let directory = tempfile::tempdir().unwrap();
    let cases: [(&str, &[u8], &str); 4] = [
        ("one byte", &[0x78], "could not be decoded"),
        ("header only", &[0x78, 0x9C], "ends inside its deflate data"),
        ("bad header", &[0x00], "could not be decoded"),
        (
            "cut data",
            &[0x78, 0x9C, 0x4B],
            "ends inside its deflate data",
        ),
    ];
    for (name, data, wording) in cases {
        for dictionary in ["/Filter /FlateDecode", "/Filter [/FlateDecode]"] {
            let error =
                convert(&directory, name, &pdf_with_pages(&[(dictionary, data)])).unwrap_err();
            assert!(
                error.contains(&format!("Flate content stream {wording}")),
                "{name}: {error}"
            );
        }
    }
}
