use super::support::*;
use crate::common::convert_to;
use iqleb_core::OutputFormat;
use tempfile::TempDir;

#[test]
fn converts_to_docx_markdown_and_plain_text() {
    let dir = TempDir::new().expect("tempdir");
    let path = copy_fixture(dir.path(), "gutenberg-alice.fb2");
    let docx = convert_to(&path, OutputFormat::Docx);
    assert!(std::fs::read(&docx).expect("docx").starts_with(b"PK"));
    let markdown =
        std::fs::read_to_string(convert_to(&path, OutputFormat::Markdown)).expect("markdown");
    assert!(
        markdown.contains("# Chapter I Down the Rabbit\\-Hole"),
        "{markdown}"
    );
    assert!(markdown.contains("*very*"), "{markdown}");
    assert!(markdown.contains("## The Fall"), "{markdown}");
    let text = std::fs::read_to_string(convert_to(&path, OutputFormat::PlainText)).expect("text");
    assert!(text.find("Chapter I") < text.find("Chapter II"), "{text}");
    assert!(
        text.find("Chapter II") < text.find("A riverbank near Oxford."),
        "{text}"
    );
}

#[test]
fn cyrillic_and_arabic_survive_plain_text_output() {
    let dir = TempDir::new().expect("tempdir");
    for (name, expected) in [
        ("pushkin-windows-1251.fb2", "Я помню чудное мгновенье:"),
        ("mutanabbi-arabic.fb2", "الخيل والليل والبيداء تعرفني"),
    ] {
        let path = copy_fixture(dir.path(), name);
        let text =
            std::fs::read_to_string(convert_to(&path, OutputFormat::PlainText)).expect("text");
        assert!(text.contains(expected), "{text}");
    }
}

#[test]
fn inspect_reports_the_document_family() {
    let dir = TempDir::new().expect("tempdir");
    let path = copy_fixture(dir.path(), "gutenberg-alice.fb2");
    let info = crate::common::inspect(&path);
    assert_eq!(info.family, iqleb_core::Family::Document);
    assert_eq!(info.format, iqleb_core::InputFormat::Fb2);
}

#[test]
fn a_refusal_leaves_no_output() {
    let dir = TempDir::new().expect("tempdir");
    let path = write(dir.path(), "<?xml version=\"1.0\"?><nope/>");
    let output = path.with_extension("docx");
    let options = iqleb_core::ConvertOptions {
        to: OutputFormat::Docx,
        ..Default::default()
    };
    let error = iqleb_core::convert(&path, &output, &options, |_| {}).expect_err("refused");
    assert!(error.to_string().contains("FictionBook"), "{error}");
    assert!(!output.exists());
}

#[test]
fn a_book_with_two_authors_names_both_in_word() {
    let dir = TempDir::new().expect("tempdir");
    let authors = "<author><first-name>Mira</first-name><last-name>Invented</last-name></author><author><first-name>Tomas</first-name><last-name>Imagined</last-name></author>";
    let path = write(
        dir.path(),
        book(authors, "<body><section><p>Text.</p></section></body>", ""),
    );
    let docx = std::fs::File::open(convert_to(&path, OutputFormat::Docx)).expect("docx");
    let mut package = zip::ZipArchive::new(docx).expect("package");
    let part = package.by_name("docProps/core.xml").expect("properties");
    let properties = std::io::read_to_string(part).expect("properties text");
    assert!(
        properties.contains("<dc:creator>Mira Invented; Tomas Imagined</dc:creator>"),
        "{properties}"
    );
}
