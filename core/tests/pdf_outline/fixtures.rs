use std::fs;
use std::path::{Path, PathBuf};

use super::support::outline_of;

const TRUE_POSITIVES: &[&str] = &[
    "pdf/interop-libreoffice-writer.pdf heading Level1 Quarterly Report",
    "pdf/interop-libreoffice-writer.pdf heading Level2 Details",
    "pdf/interop-libreoffice-writer.pdf item 0 First item",
    "pdf/interop-libreoffice-writer.pdf item 0 Second item",
    "pdf/interop-libreoffice-writer.pdf item 0 Step one",
    "pdf/interop-libreoffice-writer.pdf item 0 Step two",
    "pdf/libreoffice-tagged-plain.pdf heading Level1 Tagged Plain Report",
    "pdf/libreoffice-tagged-plain.pdf heading Level2 Findings",
    "pdf/libreoffice-tagged.pdf heading Level1 Tagged Sample Report",
    "pdf/libreoffice-tagged.pdf heading Level2 Findings",
    "pdf/libreoffice-tagged.pdf item 0 First finding item",
    "pdf/libreoffice-tagged.pdf item 0 Second finding item",
    "pdf/libreoffice-tagged.pdf item 0 Third finding item",
];

fn pdfs(directory: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            pdfs(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "pdf") {
            found.push(path);
        }
    }
}

#[test]
fn every_inference_over_the_repository_pdf_fixtures_is_a_true_positive() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures");
    let mut found = Vec::new();
    pdfs(&root, &mut found);
    found.sort();
    let mut inferred = Vec::new();
    for path in found
        .iter()
        .filter(|path| !path.starts_with(root.join("pdf-outline")))
    {
        let Ok(report) = iqleb_core::rich_content::read_pdf(path) else {
            continue;
        };
        let outline = outline_of(&report.document);
        let relative = path.strip_prefix(&root).unwrap().display().to_string();
        let name = relative.replace('\\', "/");
        for (level, text) in outline.headings {
            inferred.push(format!("{name} heading {level:?} {text}"));
        }
        for (level, text) in outline.items {
            inferred.push(format!("{name} item {level} {text}"));
        }
    }

    assert_eq!(inferred, TRUE_POSITIVES);
}
