use crate::common::rich::{body_paragraphs, text};
use crate::pdf_to_docx_support::{
    document_xml_of_docx, image_xobject, pdf_from_objects, stream, valid_jpeg,
};
use iqleb_core::rich_content::{pdf_to_docx, read_docx, Diagnostic};
use iqleb_core::ConversionCancellation;
use std::fs;
use std::path::PathBuf;
use tempfile::TempDir;

pub(super) const HELVETICA: &str = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>";

pub(super) const GLYPHLESS: &str = "<< /Type /Font /Subtype /Type0 /BaseFont /GlyphLessFont /Encoding /Identity-H /DescendantFonts [<< /Type /Font /Subtype /CIDFontType2 /BaseFont /GlyphLessFont /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> >>] >>";

pub(super) fn pdf(content: &[u8], fonts: &[&str], extra: &[Vec<u8>]) -> Vec<u8> {
    layered_pdf(content, fonts, extra, "", "")
}

pub(super) fn layered_pdf(
    content: &[u8],
    fonts: &[&str],
    extra: &[Vec<u8>],
    catalog: &str,
    properties: &str,
) -> Vec<u8> {
    let names = (0..fonts.len())
        .map(|index| format!("/F{} {} 0 R", index + 1, index + 10))
        .collect::<Vec<_>>()
        .join(" ");
    let mut objects: Vec<Vec<u8>> = vec![
        format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>").into_bytes(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << {names} >> /XObject << /Im1 5 0 R /Fm1 6 0 R >> {properties} >> >>"
        )
        .into_bytes(),
        [
            format!("<< /Length {} >>\nstream\n", content.len()).as_bytes(),
            content,
            b"\nendstream",
        ]
        .concat(),
    ];
    for index in 0..2 {
        objects.push(
            extra
                .get(index)
                .cloned()
                .unwrap_or_else(|| b"<< >>".to_vec()),
        );
    }
    for _ in 0..3 {
        objects.push(b"<< >>".to_vec());
    }
    for font in fonts {
        objects.push(font.as_bytes().to_vec());
    }
    pdf_from_objects("1.4", &objects)
}

pub(super) fn image_object() -> Vec<u8> {
    image_xobject("/DCTDecode", &valid_jpeg())
}

pub(super) struct Converted {
    pub(super) paragraphs: Vec<String>,
    pub(super) diagnostics: Vec<Diagnostic>,
    pub(super) document_xml: String,
    pub(super) media: Vec<String>,
}

pub(super) fn convert_bytes(bytes: &[u8]) -> Converted {
    let directory = TempDir::new().unwrap();
    let source: PathBuf = directory.path().join("in.pdf");
    let destination = directory.path().join("out.docx");
    fs::write(&source, bytes).unwrap();
    let report = pdf_to_docx(&source, &destination, &ConversionCancellation::new())
        .expect("the PDF converts");
    let document = read_docx(&destination).unwrap().document;
    let paragraphs = body_paragraphs(&document)
        .map(text)
        .filter(|text| !text.is_empty())
        .collect();
    let archive = zip::ZipArchive::new(fs::File::open(&destination).unwrap()).unwrap();
    let media = archive
        .file_names()
        .filter_map(Result::ok)
        .filter(|name| name.starts_with("word/media/"))
        .map(|name| name.into_owned())
        .collect();
    Converted {
        paragraphs,
        diagnostics: report.diagnostics,
        document_xml: document_xml_of_docx(&destination),
        media,
    }
}

pub(super) fn converted(content: &str) -> Converted {
    convert_bytes(&pdf(content.as_bytes(), &[HELVETICA], &[]))
}

pub(super) fn invisible_warnings(converted: &Converted) -> Vec<&Diagnostic> {
    converted
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.construct == "invisible text")
        .collect()
}

pub(super) fn flate_image_object() -> Vec<u8> {
    [
        b"<< /Type /XObject /Subtype /Image /Width 60 /Height 20 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length 4 >>\nstream\n".as_slice(),
        b"abcd",
        b"\nendstream",
    ]
    .concat()
}

pub(super) fn kept_warnings(converted: &Converted) -> Vec<&Diagnostic> {
    invisible_warnings(converted)
        .into_iter()
        .filter(|diagnostic| diagnostic.message.contains("kept because"))
        .collect()
}

pub(super) fn scan_pdf(pages: Vec<(String, Vec<u8>)>) -> Vec<u8> {
    let count = pages.len();
    let kids = (0..count)
        .map(|index| format!("{} 0 R", 3 + index))
        .collect::<Vec<_>>()
        .join(" ");
    let mut objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {count} >>").into_bytes(),
    ];
    for index in 0..count {
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {} 0 R /Resources << /Font << /F1 {} 0 R >> /XObject << /Im0 {} 0 R >> >> >>",
                3 + count + index,
                3 + 3 * count,
                3 + 2 * count + index
            )
            .into_bytes(),
        );
    }
    for (content, _) in &pages {
        objects.push(stream(content).into_bytes());
    }
    for (_, image) in pages {
        objects.push(image);
    }
    objects.push(HELVETICA.into());
    pdf_from_objects("1.4", &objects)
}
