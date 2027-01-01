use crate::support::{ensure, with_conversions, word, Rng};
use iqleb_core::OutputFormat;
use std::io::Write;
use std::path::{Path, PathBuf};

const SECTIONS: u32 = 100;
const PDF_PAGES: usize = 20;
const PDF_LINES: u32 = 40;

pub fn document_markdown() -> PathBuf {
    ensure("document.md", write_markdown)
}

pub fn document_pdf() -> PathBuf {
    ensure("document.pdf", write_pdf)
}

pub fn document_fixtures() -> Vec<(&'static str, PathBuf)> {
    let mut fixtures = with_conversions("md", document_markdown(), "document", &document_targets());
    fixtures.insert(1, ("pdf", document_pdf()));
    fixtures
}

pub fn document_targets() -> [OutputFormat; 4] {
    [
        OutputFormat::Markdown,
        OutputFormat::Html,
        OutputFormat::Docx,
        OutputFormat::PlainText,
    ]
}

fn sentence(rng: &mut Rng) -> String {
    let words: Vec<_> = (0..10).map(|_| word(rng)).collect();
    format!("{}.", words.join(" "))
}

fn write_markdown(path: &Path) {
    let mut out = crate::support::create(path);
    let mut rng = Rng::new(37);
    for section in 1..=SECTIONS {
        writeln!(
            out,
            "## Section {section}\n\n{} **{}** {}\n\n- {}\n- {}\n\n| name | value |\n| --- | --- |\n| {} | {section} |\n",
            sentence(&mut rng),
            word(&mut rng),
            sentence(&mut rng),
            sentence(&mut rng),
            sentence(&mut rng),
            word(&mut rng),
        )
        .expect("write markdown");
    }
    out.flush().expect("flush markdown");
}

fn write_pdf(path: &Path) {
    let mut rng = Rng::new(41);
    let kids: Vec<_> = (0..PDF_PAGES)
        .map(|page| format!("{} 0 R", 4 + page * 2))
        .collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {PDF_PAGES} >>",
            kids.join(" ")
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    for page in 0..PDF_PAGES {
        let mut content = "BT /F1 10 Tf 14 TL 50 760 Td\n".to_string();
        for _ in 0..PDF_LINES {
            content.push_str(&format!("({}) Tj T*\n", sentence(&mut rng)));
        }
        content.push_str("ET");
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
            5 + page * 2
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ));
    }
    let mut out = "%PDF-1.4\n".to_string();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.push_str(&format!("{} 0 obj\n{object}\nendobj\n", index + 1));
    }
    let xref = out.len();
    let size = objects.len() + 1;
    out.push_str(&format!("xref\n0 {size}\n0000000000 65535 f \n"));
    for offset in offsets {
        out.push_str(&format!("{offset:010} 00000 n \n"));
    }
    out.push_str(&format!(
        "trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n"
    ));
    std::fs::write(path, out).expect("write pdf");
}
