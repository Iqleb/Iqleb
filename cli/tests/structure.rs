use crate::common::{iqleb, write_file};
use rust_xlsxwriter::{DocProperties, Workbook};
use std::path::Path;

fn report(path: &Path) -> String {
    let output = iqleb()
        .args(["inspect", "--structure"])
        .arg(path)
        .output()
        .unwrap();
    assert!(output.status.success(), "{path:?} {output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(
        !text.contains("Canary") && !text.contains("93847561"),
        "{text}"
    );
    let words = include_str!("../src/structure.txt");
    for token in text.split_whitespace() {
        assert!(
            token.parse::<u64>().is_ok() || words.split_whitespace().any(|w| w == token),
            "{token}"
        );
    }
    assert!(text.starts_with(&format!(
        "Iqleb {}\nsystem ",
        env!("CARGO_PKG_VERSION").replace('.', " ")
    )));
    assert!(text.contains("\nwriter "));
    text
}

#[test]
fn structure_omits_names_text_paths_and_numbers_from_cells() {
    let dir = tempfile::Builder::new()
        .prefix("CanaryDirectory")
        .tempdir()
        .unwrap();
    for (ext, data, expected) in [
        (
            "csv",
            "CanaryColumn,CanaryNumber\nCanaryValue,93847561\n",
            "columns 2",
        ),
        (
            "tsv",
            "CanaryColumn\tCanaryNumber\nCanaryValue\t93847561\n",
            "columns 2",
        ),
        (
            "psv",
            "CanaryColumn|CanaryNumber\nCanaryValue|93847561\n",
            "columns 2",
        ),
        ("json", r#"[{"CanaryField":"CanaryValue"}]"#, "columns 1"),
        ("jsonl", "{\"CanaryKey\":\"CanaryValue\"}\n", "columns 1"),
        (
            "md",
            "# CanaryHeading\n\n[CanaryLink](https://CanaryHost/CanaryPath) CanaryBody",
            "paragraphs",
        ),
        (
            "html",
            "<html><head><title>CanaryTitle</title></head><body><p>CanaryBody</p></body></html>",
            "paragraphs",
        ),
        (
            "srt",
            "1\n00:00:01,000 --> 00:00:02,000\nCanarySubtitle\n\n",
            "cues 1",
        ),
        (
            "vtt",
            "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nCanaryCaption\n\n",
            "cues 1",
        ),
        (
            "obj",
            "o CanaryObject\ng CanaryGroup\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n",
            "triangles 1",
        ),
    ] {
        let path = write_file(dir.path(), &format!("CanaryFile.{ext}"), data);
        let text = report(&path);
        assert!(
            text.contains(expected) && text.contains("writer unknown 1"),
            "{text}"
        );
    }
}

#[test]
fn structure_counts_names_and_only_recognizes_exact_program_names() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("CanaryBook.xlsx");
    let mut book = Workbook::new();
    book.set_properties(
        &DocProperties::new()
            .set_title("CanaryTitle")
            .set_subject("CanarySubject")
            .set_author("CanaryAuthor")
            .set_manager("CanaryManager")
            .set_company("CanaryCompany")
            .set_category("CanaryCategory")
            .set_keywords("CanaryKeywords")
            .set_comment("CanaryComment")
            .set_status("CanaryStatus"),
    );
    let sheet = book.add_worksheet();
    sheet.set_name("CanarySheet").unwrap();
    sheet.write_string(0, 0, "CanaryHeader").unwrap();
    sheet.write_string(1, 0, "CanaryCell").unwrap();
    book.save(&path).unwrap();
    let text = report(&path);
    assert!(
        text.contains("format xlsx\nwriter Microsoft Excel 1"),
        "{text}"
    );
    assert!(text.contains("sheets 1\nunknown 2"), "{text}");

    let db = dir.path().join("CanaryData.sqlite");
    rusqlite::Connection::open(&db).unwrap().execute_batch(
        "CREATE TABLE CanaryTable (CanaryColumn TEXT); INSERT INTO CanaryTable VALUES ('CanaryRow');"
    ).unwrap();
    assert!(report(&db).contains("columns 1"));
}

#[test]
fn structure_errors_never_echo_arguments_or_reader_diagnostics() {
    let dir = tempfile::tempdir().unwrap();
    let invalid = write_file(dir.path(), "CanaryBroken.xlsx", "CanaryMalformed");
    let valid = write_file(dir.path(), "CanaryValid.csv", "CanaryColumn\nCanaryValue\n");
    for (path, args) in [
        (&invalid, vec!["--structure"]),
        (&valid, vec!["--structure", "--json"]),
        (&valid, vec!["--sheet", "CanarySheet", "--structure"]),
        (&valid, vec!["--structure", "--schema-file", "CanarySchema"]),
        (&valid, vec!["--structure", "--CanaryOption"]),
        (&valid, vec!["--structure=CanaryValue"]),
        (&dir.path().join("CanaryMissing.csv"), vec!["--structure"]),
    ] {
        let output = iqleb()
            .arg("inspect")
            .arg(path)
            .args(args)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert_eq!(output.stderr, b"inspection failed\n");
    }
}

#[test]
fn structure_filters_writer_metadata_and_archive_paths() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("CanaryDocument.docx");
    for (writer, expected) in [
        ("Iqleb", "Iqleb"),
        ("Microsoft Word", "Microsoft Word"),
        ("Microsoft Word CanarySuffix", "unknown"),
        ("Microsoft Word 93847561", "unknown"),
        ("Microsoft Excel Word", "unknown"),
        ("CanaryWriter", "unknown"),
        ("Iqleb<CanaryNested/>", "unknown"),
    ] {
        let properties = format!("<Properties><Application>{writer}</Application><Company>CanaryCompany</Company></Properties>");
        crate::docx::write_stored_zip(&path, 0, &[
            ("[Content_Types].xml", br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#),
            ("_rels/.rels", br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="CanaryId" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#),
            ("word/document.xml", br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>CanaryBody</w:t></w:r></w:p></w:body></w:document>"#),
            ("docProps/app.xml", properties.as_bytes()),
            ("docProps/core.xml", b"<properties><creator>CanaryCreator</creator></properties>"),
        ]);
        let text = report(&path);
        assert!(text.contains(&format!("writer {expected} 1\n")), "{text}");
        assert!(text.contains("paragraphs 1"), "{text}");
    }
    let archive = dir.path().join("CanaryArchive.zip");
    crate::docx::write_stored_zip(
        &archive,
        0,
        &[("CanaryFolder/CanaryEntry.txt", b"CanaryText")],
    );
    assert!(report(&archive).contains("files 1"));
}

#[test]
fn structure_counts_parts_across_binary_formats() {
    let dir = tempfile::tempdir().unwrap();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures");
    let deck = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/structure/Canary.pptx");
    assert!(report(&deck).contains("pictures 1"));

    let mut video = std::fs::read(fixtures.join("video/mkv-h264-two-aac-subtitle.mkv")).unwrap();
    let encoder = b"Lavf60.16.100";
    let at = video
        .windows(encoder.len())
        .position(|v| v == encoder)
        .unwrap();
    video[at..at + encoder.len()].copy_from_slice(b"CanaryEncoder");
    let video = write_file(dir.path(), "CanaryVideo.mkv", video);
    assert!(report(&video).contains("streams 4"));

    let mut font = std::fs::read(fixtures.join("fonts/latin.ttf")).unwrap();
    for name in ["Iqleb Latin Test", "Regular"] {
        let marker = if name == "Regular" {
            "CanaryX"
        } else {
            "CanaryFamilyName"
        };
        for utf16 in [false, true] {
            let encode = |s: &str| {
                if utf16 {
                    s.encode_utf16()
                        .flat_map(u16::to_be_bytes)
                        .collect::<Vec<_>>()
                } else {
                    s.as_bytes().to_vec()
                }
            };
            let original = encode(name);
            while let Some(at) = font.windows(original.len()).position(|v| v == original) {
                font[at..at + original.len()].copy_from_slice(&encode(marker));
            }
        }
    }
    assert!(report(&write_file(dir.path(), "CanaryFont.ttf", font)).contains("glyphs "));

    let pdf = std::fs::read_to_string(fixtures.join("pdf/rectangular-table.pdf")).unwrap();
    let pdf = ["A", "B", "C", "D"]
        .iter()
        .fold(pdf, |s, field| {
            s.replace(&format!("({field})"), &format!("(Canary{field})"))
        })
        .replace("/Length 120", "/Length 144");
    assert!(report(&write_file(dir.path(), "CanaryPage.pdf", pdf)).contains("pages 1"));

    let audio = crate::audio_routes::pcm_wav(dir.path(), "CanaryAudio.wav");
    let mut wav = std::fs::read(&audio).unwrap();
    wav.extend(b"LIST\x18\0\0\0INFOINAM\x0c\0\0\0CanaryTitle\0");
    let size = (wav.len() - 8) as u32;
    wav[4..8].copy_from_slice(&size.to_le_bytes());
    std::fs::write(&audio, wav).unwrap();
    assert!(report(&audio).contains("channels 2 tags 1"));
    let image = write_file(
        dir.path(),
        "CanaryImage.svg",
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="3"><title>CanaryTitle</title><rect id="CanaryId" width="4" height="3"/></svg>"#,
    );
    assert!(report(&image).contains("frames 1 width 4 height 3"));
}

#[test]
fn structure_counts_unrecognized_opendocument_generator() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("CanaryOpenDocument.odt");
    crate::docx::write_stored_zip(&path, 0, &[
        ("mimetype", b"application/vnd.oasis.opendocument.text"),
        ("content.xml", br#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><office:body><office:text><text:p>CanaryParagraph</text:p></office:text></office:body></office:document-content>"#),
        ("meta.xml", br#"<office:document-meta xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0"><office:meta><meta:generator>LibreOffice CanaryGenerator</meta:generator><meta:initial-creator>CanaryCreator</meta:initial-creator></office:meta></office:document-meta>"#),
    ]);
    assert!(report(&path).contains("writer unknown 1\nparagraphs 1"));
}
